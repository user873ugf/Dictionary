// Plugin do Hyprland que desenha as marcas do corretor do Dicionário dentro das
// janelas. Ele não lê texto nenhum: recebe do app só retângulos e cores, pelo
// socket do Hyprland, que só o seu usuário consegue abrir.

#include "marcas.hpp"

#include <charconv>
#include <format>
#include <map>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string_view>

#include <linux/input-event-codes.h>

#include <hyprland/src/desktop/state/ViewHitTester.hpp>
#include <hyprland/src/desktop/state/ViewState.hpp>
#include <hyprland/src/desktop/state/WindowState.hpp>
#include <hyprland/src/desktop/view/WLSurface.hpp>
#include <hyprland/src/desktop/view/window/Window.hpp>
#include <hyprland/src/desktop/view/window/WindowBackend.hpp>
#include <hyprland/src/desktop/view/window/WindowPresentation.hpp>
#include <hyprland/src/event/EventBus.hpp>
#include <hyprland/src/ipc/s1/S1.hpp>
#include <hyprland/src/ipc/s2/S2.hpp>
#include <hyprland/src/managers/SeatManager.hpp>
#include <hyprland/src/pointer/PointerManager.hpp>
#include <hyprland/src/pointer/cursor/CursorShapeOverrideController.hpp>

// O app compila com a versão dele, para saber qual está ligada.
#ifndef VERSAO
#define VERSAO "manual"
#endif

static constexpr size_t           MAX_MARCAS = 500;
static SP<IPC::Socket1::SCommand> comando;
static CHyprSignalListener        aoClicar, aoRolar, aoMover;
// O clique no selo não chega ao programa: nem o aperto nem a soltura.
static bool soltarNoSelo = false;
static bool maoNoSelo    = false;

std::string enderecoDe(const PHLWINDOW& janela) {
    return std::format("0x{:x}", reinterpret_cast<uintptr_t>(janela.get()));
}

void avisar(const std::string& dados) {
    IPC::Socket2::sock()->postEvent({.event = "dicionario", .data = dados});
}

static CMarcas* marcasDe(const PHLWINDOW& janela) {
    for (const auto& d : janela->presentation().decorations()) {
        if (d->getDisplayName() == "Dicionario")
            return dynamic_cast<CMarcas*>(d.get());
    }
    return nullptr;
}

static PHLWINDOW acharJanela(const std::string& endereco) {
    for (const auto& w : Desktop::windowState()->windows()) {
        if (validMapped(w) && enderecoDe(w) == endereco)
            return w;
    }
    return nullptr;
}

template <typename T>
static bool lerNumero(std::string_view texto, T& saida, int base = 10) {
    const auto R = std::from_chars(texto.data(), texto.data() + texto.size(), saida, base);
    return R.ec == std::errc{} && R.ptr == texto.data() + texto.size();
}

static std::vector<std::string_view> separar(std::string_view texto) {
    std::vector<std::string_view> partes;
    for (size_t i = 0; i <= texto.size();) {
        const auto FIM = std::min(texto.find(',', i), texto.size());
        partes.push_back(texto.substr(i, FIM - i));
        i = FIM + 1;
    }
    return partes;
}

static std::optional<CBox> lerCaixa(const std::vector<std::string_view>& p) {
    int n[4];
    for (size_t i = 0; i < 4; ++i) {
        if (i >= p.size() || !lerNumero(p[i], n[i]) || std::abs(n[i]) > 20000)
            return std::nullopt;
    }
    if (n[2] <= 0 || n[3] <= 0)
        return std::nullopt;
    return CBox{sc<double>(n[0]), sc<double>(n[1]), sc<double>(n[2]), sc<double>(n[3])};
}

static std::optional<CHyprColor> lerCor(std::string_view texto) {
    uint32_t cor = 0;
    if (!lerNumero(texto, cor, 16))
        return std::nullopt;
    return CHyprColor{sc<uint64_t>(cor)};
}

// "x,y,largura,altura,erro,linha,espessura,AARRGGBB da linha,AARRGGBB do fundo"
static std::optional<SMarca> lerMarca(std::string_view texto) {
    static const std::map<std::string_view, eLinha> LINHAS = {
        {"none", eLinha::NENHUMA},      {"straight", eLinha::RETA},     {"wavy", eLinha::ONDULADA},
        {"dotted", eLinha::PONTILHADA}, {"dashed", eLinha::TRACEJADA}, {"double", eLinha::DUPLA},
    };

    const auto P     = separar(texto);
    const auto CAIXA = lerCaixa(P);
    if (!CAIXA || P.size() != 9)
        return std::nullopt;

    SMarca     marca;
    int        espessura = 0;
    const auto LINHA     = LINHAS.find(P[5]);
    const auto COR       = lerCor(P[7]);
    const auto FUNDO     = lerCor(P[8]);
    if (!lerNumero(P[4], marca.erro) || LINHA == LINHAS.end() || !lerNumero(P[6], espessura) || espessura < 1 || espessura > 6 || !COR || !FUNDO)
        return std::nullopt;

    marca.caixa     = *CAIXA;
    marca.linha     = LINHA->second;
    marca.espessura = espessura;
    marca.cor       = *COR;
    marca.fundo     = *FUNDO;
    return marca;
}

// "x,y,largura,altura,erros,conteúdo,raio" e quatro cores AARRGGBB: a da bolinha,
// a do fundo, a da borda e a da letra.
static std::optional<SSelo> lerSelo(std::string_view texto) {
    static const std::map<std::string_view, eConteudo> CONTEUDOS = {
        {"completo", eConteudo::COMPLETO},
        {"numero", eConteudo::NUMERO},
        {"bola", eConteudo::BOLA},
    };

    const auto P     = separar(texto);
    const auto CAIXA = lerCaixa(P);
    if (!CAIXA || P.size() != 11)
        return std::nullopt;

    SSelo      selo;
    const auto CONTEUDO = CONTEUDOS.find(P[5]);
    const auto BOLA = lerCor(P[7]), FUNDO = lerCor(P[8]), BORDA = lerCor(P[9]), LETRA = lerCor(P[10]);
    if (!lerNumero(P[4], selo.erros) || selo.erros < 1 || CONTEUDO == CONTEUDOS.end() || !lerNumero(P[6], selo.estilo.raio) || selo.estilo.raio < 0 || !BOLA ||
        !FUNDO || !BORDA || !LETRA)
        return std::nullopt;
    selo.caixa           = *CAIXA;
    selo.estilo.conteudo = CONTEUDO->second;
    selo.estilo.bola     = *BOLA;
    selo.estilo.fundo    = *FUNDO;
    selo.estilo.borda    = *BORDA;
    selo.estilo.letra    = *LETRA;
    return selo;
}

static void ajustarCursor();

static void apagarTudo(const PHLWINDOW& menos = nullptr) {
    for (const auto& w : Desktop::windowState()->windows()) {
        if (!w || w == menos)
            continue;
        if (auto* d = marcasDe(w))
            d->definir({}, {}, false);
    }
}

static std::string marcar(std::istringstream& entrada) {
    std::string endereco, palavra;
    entrada >> endereco;
    const auto JANELA = acharJanela(endereco);
    if (!JANELA)
        return "erro: janela nao encontrada";

    std::vector<SMarca> marcas;
    SSelo               selo;
    bool                lista = false;
    while (entrada >> palavra) {
        if (palavra == "lista") {
            lista = true;
            continue;
        }
        if (palavra.starts_with("selo:")) {
            const auto S = lerSelo(std::string_view{palavra}.substr(5));
            if (!S)
                return "erro: selo invalido: " + palavra;
            selo = *S;
            continue;
        }
        auto m = lerMarca(palavra);
        if (!m)
            return "erro: marca invalida: " + palavra;
        if (marcas.size() >= MAX_MARCAS)
            return "erro: marcas demais";
        marcas.push_back(std::move(*m));
    }

    // Só um campo por vez tem marcas.
    apagarTudo(JANELA);
    auto* deco = marcasDe(JANELA);
    if (!deco) {
        auto nova = makeShared<CMarcas>(JANELA);
        deco      = nova.get();
        if (!HyprlandAPI::addWindowDecoration(PHANDLE, JANELA, std::move(nova)))
            return "erro: o Hyprland recusou a marca";
    }
    deco->definir(std::move(marcas), std::move(selo), lista);
    return "ok";
}

static std::string atender(const std::string& pedido) {
    std::istringstream entrada(pedido);
    std::string        palavra, acao;
    entrada >> palavra >> acao;

    if (acao == "marcar") {
        const auto RESPOSTA = marcar(entrada);
        ajustarCursor();
        return RESPOSTA;
    }

    if (acao == "limpar") {
        apagarTudo();
        ajustarCursor();
        return "ok";
    }

    if (acao == "estado") {
        std::string saida = "plugin do Dicionario ativo\n";
        for (const auto& w : Desktop::windowState()->windows()) {
            if (const auto* d = w ? marcasDe(w) : nullptr)
                saida += std::format("{} {}: {} marcas\n", enderecoDe(w), w->backend().metadata().appID, d->quantas());
        }
        return saida;
    }

    return "uso: hyprctl dicionario marcar <janela> [lista] [selo:x,y,l,a,erros,conteudo,raio,bola,fundo,borda,letra] [x,y,l,a,erro,linha,espessura,cor,fundo] ... | limpar | estado";
}

struct SAlvo {
    PHLWINDOW janela;
    CMarcas*  marcas = nullptr;
    Vector2D  ponto;
};

// Marcas da janela debaixo do mouse. Nada se o mouse está num menu dela ou
// numa camada por cima (uma barra, o próprio balão). A lista da barra de endereço
// é a exceção: ela fica por cima do campo.
static std::optional<SAlvo> alvoDoMouse() {
    const auto FOCO = g_pSeatManager->m_state.pointerFocus.lock();
    const auto SUP  = FOCO ? Desktop::View::CWLSurface::fromResource(FOCO) : nullptr;
    const auto VISTA = SUP ? SUP->view() : nullptr;
    using namespace Desktop::View;
    const bool MENU = VISTA && VISTA->type() == VIEW_TYPE_POPUP;
    if (!VISTA || (!MENU && VISTA->type() != VIEW_TYPE_WINDOW && VISTA->type() != VIEW_TYPE_SUBSURFACE))
        return std::nullopt;

    const auto MOUSE  = Pointer::mgr()->untransformedPosition();
    const auto JANELA = Desktop::viewState()->hitTest().windowAt(MOUSE, RESERVED_EXTENTS | INPUT_EXTENTS | ALLOW_FLOATING);
    if (!validMapped(JANELA))
        return std::nullopt;
    auto* marcas = marcasDe(JANELA);
    if (!marcas || (MENU && !marcas->temLista()))
        return std::nullopt;
    return SAlvo{JANELA, marcas, MOUSE - JANELA->position(IGeometric::GEOMETRIC_CURRENT)};
}

// Mão em cima do selo, que é um botão. O programa embaixo dele não sabe disso e
// pediria o cursor de texto.
static void ajustarCursor() {
    const auto ALVO = alvoDoMouse();
    const bool MAO  = ALVO && ALVO->marcas->noSelo(ALVO->ponto);
    if (MAO == maoNoSelo)
        return;
    maoNoSelo = MAO;
    if (MAO)
        Pointer::Cursor::overrideController->setOverride("pointer", Pointer::Cursor::CURSOR_OVERRIDE_UNKNOWN);
    else
        Pointer::Cursor::overrideController->unsetOverride(Pointer::Cursor::CURSOR_OVERRIDE_UNKNOWN);
}

static void clicou(const IPointer::SButtonEvent& e, Event::SCallbackInfo& info) {
    if (e.button != BTN_LEFT)
        return;
    if (e.state != WL_POINTER_BUTTON_STATE_PRESSED) {
        if (soltarNoSelo)
            info.cancelled = true;
        soltarNoSelo = false;
        return;
    }
    const auto ALVO = alvoDoMouse();
    if (!ALVO)
        return;
    if (ALVO->marcas->noSelo(ALVO->ponto)) {
        info.cancelled = true;
        soltarNoSelo   = true;
        avisar("selo," + enderecoDe(ALVO->janela));
    } else if (const auto* M = ALVO->marcas->marcaEm(ALVO->ponto))
        avisar(std::format("marca,{},{}", enderecoDe(ALVO->janela), M->erro));
}

static void rolou() {
    const auto ALVO = alvoDoMouse();
    // A primeira esconde; as seguintes só avisam que ainda está rolando.
    if (ALVO) {
        ALVO->marcas->esconder();
        avisar("rolou," + enderecoDe(ALVO->janela));
    }
}

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    // Compilado para outra versão do Hyprland: recusa em vez de derrubar a sessão.
    const std::string RODANDO   = __hyprland_api_get_hash();
    const std::string COMPILADO = __hyprland_api_get_client_hash();
    if (RODANDO != COMPILADO)
        throw std::runtime_error("[dicionario] compilado para outra versao do Hyprland");

    comando = HyprlandAPI::registerHyprCtlCommand(PHANDLE,
                                                  IPC::Socket1::SCommand{
                                                      .name    = "dicionario",
                                                      .match   = IPC::Socket1::COMMAND_MATCH_PREFIX,
                                                      .handler = [](const IPC::Socket1::SRequest& r) -> IPC::Socket1::SResponse { return atender(r.command); },
                                                  });
    if (!comando)
        throw std::runtime_error("[dicionario] nao consegui registrar o comando do hyprctl");

    aoClicar = Event::bus()->m_events.input.mouse.button.listen([](IPointer::SButtonEvent e, Event::SCallbackInfo& info) { clicou(e, info); });
    aoRolar  = Event::bus()->m_events.input.mouse.axis.listen([](IPointer::SAxisEvent, Event::SCallbackInfo&) { rolou(); });
    aoMover  = Event::bus()->m_events.input.mouse.move.listen([](Vector2D, Event::SCallbackInfo&) { ajustarCursor(); });

    return {"dicionario-marcas", "Marcas do corretor do Dicionario dentro das janelas", "user873ugf", VERSAO};
}

APICALL EXPORT void PLUGIN_EXIT() {
    aoClicar.reset();
    aoRolar.reset();
    aoMover.reset();
    if (maoNoSelo)
        Pointer::Cursor::overrideController->unsetOverride(Pointer::Cursor::CURSOR_OVERRIDE_UNKNOWN);
    if (comando)
        HyprlandAPI::unregisterHyprCtlCommand(PHANDLE, comando);
    comando.reset();
}
