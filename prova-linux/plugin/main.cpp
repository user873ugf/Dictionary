#include "marcas.hpp"

#include <charconv>
#include <format>
#include <optional>
#include <sstream>
#include <stdexcept>

#include <hyprland/src/desktop/state/FocusState.hpp>
#include <hyprland/src/desktop/state/WindowState.hpp>
#include <hyprland/src/desktop/view/window/Window.hpp>
#include <hyprland/src/desktop/view/window/WindowBackend.hpp>
#include <hyprland/src/desktop/view/window/WindowPresentation.hpp>
#include <hyprland/src/ipc/s1/S1.hpp>

static constexpr size_t           MAX_MARCAS = 2000;
static SP<IPC::Socket1::SCommand> comando;

static CMarcas* marcasDe(const PHLWINDOW& janela) {
    for (const auto& d : janela->presentation().decorations()) {
        if (d->getDisplayName() == "Dicionario")
            return dynamic_cast<CMarcas*>(d.get());
    }
    return nullptr;
}

static PHLWINDOW acharJanela(const std::string& nome) {
    if (nome == "ativa")
        return Desktop::focusState()->window();

    for (const auto& w : Desktop::windowState()->windows()) {
        if (validMapped(w) && std::format("0x{:x}", reinterpret_cast<uintptr_t>(w.get())) == nome)
            return w;
    }
    return nullptr;
}

// "x,y,largura,altura" com cor opcional em AARRGGBB: "10,20,80,18,ffe5484d".
static std::optional<SMarca> lerMarca(const std::string& texto) {
    int         n[4];
    const char* p   = texto.data();
    const char* fim = p + texto.size();

    for (int i = 0; i < 4; ++i) {
        if (i > 0 && (p == fim || *p++ != ','))
            return std::nullopt;
        const auto R = std::from_chars(p, fim, n[i]);
        if (R.ec != std::errc{} || std::abs(n[i]) > 100000)
            return std::nullopt;
        p = R.ptr;
    }

    uint32_t cor = 0xffe5484d;
    if (p != fim) {
        if (*p++ != ',')
            return std::nullopt;
        const auto R = std::from_chars(p, fim, cor, 16);
        if (R.ec != std::errc{} || R.ptr != fim)
            return std::nullopt;
    }

    if (n[2] <= 0 || n[3] <= 0)
        return std::nullopt;
    return SMarca{CBox{sc<double>(n[0]), sc<double>(n[1]), sc<double>(n[2]), sc<double>(n[3])}, CHyprColor{sc<uint64_t>(cor)}};
}

static std::string aplicar(const PHLWINDOW& janela, std::vector<SMarca> marcas) {
    const auto N      = marcas.size();
    auto*      deco   = marcasDe(janela);
    if (!deco) {
        auto nova = makeShared<CMarcas>(janela);
        deco      = nova.get();
        if (!HyprlandAPI::addWindowDecoration(PHANDLE, janela, std::move(nova)))
            return "erro: o Hyprland recusou a marca";
    }
    deco->definir(std::move(marcas));
    return std::format("ok: {} marcas em {}", N, janela->backend().metadata().appID);
}

static std::string atender(const std::string& pedido) {
    std::istringstream entrada(pedido);
    std::string        palavra, acao, alvo;
    entrada >> palavra >> acao;

    if (acao == "limpar") {
        for (const auto& w : Desktop::windowState()->windows()) {
            if (auto* d = marcasDe(w))
                d->definir({});
        }
        return "ok: marcas apagadas";
    }

    if (acao == "estado") {
        std::string saida = "plugin do Dicionario ativo\n";
        for (const auto& w : Desktop::windowState()->windows()) {
            if (const auto* d = marcasDe(w))
                saida += std::format("{} {}: {} marcas\n", std::format("0x{:x}", reinterpret_cast<uintptr_t>(w.get())), w->backend().metadata().appID, d->quantas());
        }
        return saida;
    }

    if (acao != "fixo" && acao != "marcar")
        return "uso: hyprctl dicionario fixo [janela] | marcar <janela> x,y,l,a[,AARRGGBB] ... | limpar | estado";

    if (!(entrada >> alvo))
        alvo = "ativa";
    const auto JANELA = acharJanela(alvo);
    if (!validMapped(JANELA))
        return "erro: janela nao encontrada";

    std::vector<SMarca> marcas;
    if (acao == "fixo") {
        marcas = {*lerMarca("60,60,140,20,ffe5484d"), *lerMarca("220,60,90,20,ff3e8ede"), *lerMarca("60,100,200,20,ffe2a336")};
    } else {
        while (entrada >> palavra) {
            const auto M = lerMarca(palavra);
            if (!M)
                return "erro: marca invalida: " + palavra;
            if (marcas.size() >= MAX_MARCAS)
                return "erro: marcas demais";
            marcas.push_back(*M);
        }
    }
    return aplicar(JANELA, std::move(marcas));
}

APICALL EXPORT std::string PLUGIN_API_VERSION() {
    return HYPRLAND_API_VERSION;
}

APICALL EXPORT PLUGIN_DESCRIPTION_INFO PLUGIN_INIT(HANDLE handle) {
    PHANDLE = handle;

    // Compilado para outra versão do Hyprland: recusa em vez de derrubar a sessão.
    const std::string RODANDO   = __hyprland_api_get_hash();
    const std::string COMPILADO = __hyprland_api_get_client_hash();
    if (RODANDO != COMPILADO) {
        HyprlandAPI::addNotification(PHANDLE, "[Dicionario] Compile o plugin de novo: o Hyprland mudou de versao.", CHyprColor{1.0, 0.2, 0.2, 1.0}, 8000);
        throw std::runtime_error("[dicionario] versao diferente do Hyprland");
    }

    comando = HyprlandAPI::registerHyprCtlCommand(PHANDLE,
                                                  IPC::Socket1::SCommand{
                                                      .name    = "dicionario",
                                                      .match   = IPC::Socket1::COMMAND_MATCH_PREFIX,
                                                      .handler = [](const IPC::Socket1::SRequest& r) -> IPC::Socket1::SResponse { return atender(r.command); },
                                                  });
    if (!comando)
        throw std::runtime_error("[dicionario] nao consegui registrar o comando do hyprctl");

    HyprlandAPI::addNotification(PHANDLE, "[Dicionario] Plugin de marcas ligado", CHyprColor{0.2, 0.8, 0.4, 1.0}, 4000);
    return {"dicionario-marcas", "Sublinhados do Dicionario dentro das janelas (prova de conceito)", "user873ugf", "0.1"};
}

APICALL EXPORT void PLUGIN_EXIT() {
    if (comando)
        HyprlandAPI::unregisterHyprCtlCommand(PHANDLE, comando);
    comando.reset();
}
