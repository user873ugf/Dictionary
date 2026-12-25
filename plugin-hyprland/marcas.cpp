#include "marcas.hpp"

#include <algorithm>
#include <cmath>
#include <numbers>

#include <cairo/cairo.h>
#include <pango/pangocairo.h>

#include <hyprland/src/desktop/view/WLSurface.hpp>
#include <hyprland/src/desktop/view/window/Window.hpp>
#include <hyprland/src/desktop/view/window/WindowBackend.hpp>
#include <hyprland/src/layout/LayoutManager.hpp>
#include <hyprland/src/layout/supplementary/DragController.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/render/WindowRenderPresentation.hpp>
#include <hyprland/src/render/pass/TexPassElement.hpp>

using namespace Desktop::View;

static bool redimensionandoComMouse() {
    const auto& ARRASTE = g_layoutManager->dragController();
    return ARRASTE->target() && ARRASTE->mode() == MBIND_RESIZE;
}

static void usarCor(cairo_t* cr, const CHyprColor& cor) {
    cairo_set_source_rgba(cr, cor.r, cor.g, cor.b, cor.a);
}

static void retanguloRedondo(cairo_t* cr, double x, double y, double l, double a, double raio) {
    constexpr double PI = std::numbers::pi;
    raio                = std::min({raio, l / 2, a / 2});
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + l - raio, y + raio, raio, -PI / 2, 0);
    cairo_arc(cr, x + l - raio, y + a - raio, raio, 0, PI / 2);
    cairo_arc(cr, x + raio, y + a - raio, raio, PI / 2, PI);
    cairo_arc(cr, x + raio, y + raio, raio, PI, 3 * PI / 2);
    cairo_close_path(cr);
}

// Desenha em pixels lógicos numa imagem do tamanho real do monitor.
template <typename F>
static SP<Render::ITexture> fazerImagem(const Vector2D& tamanho, double escala, F&& desenhar) {
    const int LARGURA = std::max(1, sc<int>(std::ceil(tamanho.x * escala)));
    const int ALTURA  = std::max(1, sc<int>(std::ceil(tamanho.y * escala)));

    auto*     folha = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, LARGURA, ALTURA);
    auto*     cr    = cairo_create(folha);
    cairo_scale(cr, escala, escala);
    desenhar(cr);
    cairo_surface_flush(folha);

    auto imagem = g_pHyprRenderer->createTexture(folha);
    cairo_destroy(cr);
    cairo_surface_destroy(folha);
    return imagem;
}

// Mesmo desenho da prévia nas Configurações (src/lib/underline.ts).
static void desenharMarca(cairo_t* cr, const SMarca& marca) {
    const double L = marca.caixa.w, A = marca.caixa.h, E = marca.espessura;

    if (marca.fundo.a > 0) {
        usarCor(cr, marca.fundo);
        retanguloRedondo(cr, 0, 0, L, A, 2);
        cairo_fill(cr);
    }

    usarCor(cr, marca.cor);
    switch (marca.linha) {
        case eLinha::NENHUMA: break;
        case eLinha::RETA:
            cairo_rectangle(cr, 0, A - E, L, E);
            cairo_fill(cr);
            break;
        case eLinha::DUPLA:
            cairo_rectangle(cr, 0, A - 3 * E, L, E);
            cairo_rectangle(cr, 0, A - E, L, E);
            cairo_fill(cr);
            break;
        case eLinha::TRACEJADA:
            for (double x = 0; x < L; x += 3 * E)
                cairo_rectangle(cr, x, A - E, std::min(2 * E, L - x), E);
            cairo_fill(cr);
            break;
        case eLinha::PONTILHADA:
            for (double x = E / 2; x <= L; x += 2 * E) {
                cairo_new_sub_path(cr);
                cairo_arc(cr, x, A - E / 2, E / 2, 0, 2 * std::numbers::pi);
            }
            cairo_fill(cr);
            break;
        case eLinha::ONDULADA: {
            const double ALTURA = (E + 1) / 2, PASSO = std::max(4.0, 4 * E) / 2;
            const double MEIO = A - ALTURA - E / 2;
            cairo_set_line_width(cr, E);
            cairo_move_to(cr, 0, MEIO);
            for (double x = 0, lado = -1; x < L; x += PASSO, lado = -lado)
                cairo_curve_to(cr, x + PASSO / 3, MEIO + lado * ALTURA * 4 / 3, x + 2 * PASSO / 3, MEIO + lado * ALTURA * 4 / 3, x + PASSO, MEIO);
            cairo_stroke(cr);
            break;
        }
    }
}

// Mesmo desenho da prévia nas Configurações (src/lib/badge.ts). As medidas são
// proporcionais à altura.
static void desenharSelo(cairo_t* cr, const SSelo& selo) {
    const double L = selo.caixa.w, A = selo.caixa.h;
    const auto&  ESTILO = selo.estilo;

    cairo_push_group(cr);
    retanguloRedondo(cr, 0, 0, L, A, ESTILO.raio);
    usarCor(cr, ESTILO.borda.modifyA(1.F));
    cairo_fill(cr);
    retanguloRedondo(cr, 1, 1, L - 2, A - 2, std::max(0, ESTILO.raio - 1));
    usarCor(cr, ESTILO.fundo.modifyA(1.F));
    cairo_fill(cr);

    const double BOLA     = A * 0.32;
    const auto   POR_BOLA = [&](double x) {
        usarCor(cr, ESTILO.bola.modifyA(1.F));
        cairo_arc(cr, x + BOLA / 2, A / 2, BOLA / 2, 0, 2 * std::numbers::pi);
        cairo_fill(cr);
    };

    if (ESTILO.conteudo == eConteudo::BOLA)
        POR_BOLA((L - BOLA) / 2);
    else {
        std::string texto = selo.erros > 99 ? "99+" : std::to_string(selo.erros);
        if (ESTILO.conteudo == eConteudo::COMPLETO)
            texto += selo.erros == 1 ? " erro" : " erros";

        auto* layout = pango_cairo_create_layout(cr);
        auto* fonte  = pango_font_description_from_string("sans-serif 600");
        pango_font_description_set_absolute_size(fonte, A * 0.465 * PANGO_SCALE);
        pango_layout_set_font_description(layout, fonte);
        pango_layout_set_text(layout, texto.c_str(), -1);
        int l = 0, a = 0;
        pango_layout_get_pixel_size(layout, &l, &a);

        const double FOLGA = A * 0.21;
        const double X     = (L - (BOLA + FOLGA + l)) / 2;
        POR_BOLA(X);
        usarCor(cr, ESTILO.letra.modifyA(1.F));
        cairo_move_to(cr, X + BOLA + FOLGA, (A - a) / 2);
        pango_cairo_show_layout(cr, layout);

        pango_font_description_free(fonte);
        g_object_unref(layout);
    }

    // A opacidade é a mesma em tudo: vale para o desenho inteiro.
    cairo_pop_group_to_source(cr);
    cairo_paint_with_alpha(cr, ESTILO.fundo.a);
}

CMarcas::CMarcas(PHLWINDOW janela) : IHyprWindowDecoration(janela), m_janela(janela) {}

void CMarcas::definir(std::vector<SMarca> marcas, SSelo selo, bool lista) {
    m_lista          = lista;
    m_marcas         = std::move(marcas);
    m_marcasVisiveis = !m_marcas.empty();
    m_seloVisivel    = selo.erros > 0;
    // O selo igual reaproveita a imagem: ele chega de novo a cada leitura.
    if (selo.erros == m_selo.erros && selo.estilo == m_selo.estilo && selo.caixa.size() == m_selo.caixa.size()) {
        selo.imagem = m_selo.imagem;
        selo.escala = m_selo.escala;
    }
    m_selo = std::move(selo);
    if (const auto JANELA = m_janela.lock(); validMapped(JANELA))
        m_tamanho = JANELA->backend().reportedSize();
    damageEntire();
}

bool CMarcas::temLista() const {
    return m_lista;
}

size_t CMarcas::quantas() const {
    return m_marcasVisiveis ? m_marcas.size() : 0;
}

bool CMarcas::esconder() {
    if (!m_marcasVisiveis)
        return false;
    m_marcasVisiveis = false;
    damageEntire();
    return true;
}

bool CMarcas::noSelo(const Vector2D& ponto) const {
    return m_seloVisivel && m_selo.caixa.containsPoint(ponto);
}

const SMarca* CMarcas::marcaEm(const Vector2D& ponto) const {
    if (!m_marcasVisiveis)
        return nullptr;
    const auto M = std::ranges::find_if(m_marcas, [&](const auto& marca) { return marca.caixa.containsPoint(ponto); });
    return M == m_marcas.end() ? nullptr : &*M;
}

SDecorationPositioningInfo CMarcas::getPositioningInfo() {
    // Não reserva espaço: a janela fica do mesmo tamanho com ou sem marcas.
    SDecorationPositioningInfo info;
    info.policy = DECORATION_POSITION_ABSOLUTE;
    return info;
}

void CMarcas::onPositioningReply(const SDecorationPositioningReply&) {}

// Janela com outro tamanho: o texto pode quebrar em outras linhas, e as
// posições não valem mais.
void CMarcas::conferirTamanho() {
    const auto JANELA = m_janela.lock();
    if ((!m_marcasVisiveis && !m_seloVisivel) || !validMapped(JANELA) || JANELA->backend().reportedSize() == m_tamanho)
        return;
    m_marcasVisiveis = false;
    m_seloVisivel    = false;
    avisar("mudou," + enderecoDe(JANELA));
}

void CMarcas::draw(Render::CRenderContext& ctx, PHLMONITOR monitor, float const& a, const Render::SWindowRenderPresentation& apresentacao) {
    const auto JANELA = m_janela.lock();
    if (!validMapped(JANELA) || !monitor)
        return;
    conferirTamanho();
    if (!m_marcasVisiveis && !m_seloVisivel)
        return;

    const auto POSICAO   = JANELA->position(IGeometric::GEOMETRIC_CURRENT) + apresentacao.workspaceOffset + apresentacao.floatingOffset - monitor->m_position;
    const auto TAMANHO   = JANELA->size(IGeometric::GEOMETRIC_CURRENT);
    const auto INFORMADO = JANELA->backend().reportedSize();
    const CBox AREA      = CBox{POSICAO, TAMANHO}.scale(monitor->m_scale).round();

    // O Hyprland desenha o conteúdo sem esticar, menos num caso: quando a janela
    // cresce e o programa ainda não redesenhou no tamanho novo. Aí a marca
    // estica igual (mesma regra de CSurfacePassElement::getTexBox).
    const auto SUPERFICIE = JANELA->wlSurface();
    Vector2D   esticar    = {1, 1};
    if (SUPERFICIE && SUPERFICIE->small() && !SUPERFICIE->m_fillIgnoreSmall && !redimensionandoComMouse() && INFORMADO.x > 0 && INFORMADO.y > 0)
        esticar = TAMANHO / INFORMADO;

    const auto POR = [&](const SP<Render::ITexture>& imagem, const CBox& c) {
        if (!imagem)
            return;
        CTexPassElement::SRenderData dados;
        dados.tex     = imagem;
        dados.box     = CBox{POSICAO.x + c.x * esticar.x, POSICAO.y + c.y * esticar.y, c.w * esticar.x, c.h * esticar.y}.scale(monitor->m_scale).round();
        dados.a       = a;
        dados.clipBox = AREA;
        g_pHyprRenderer->addPassElement(ctx, makeUnique<CTexPassElement>(std::move(dados)));
    };

    if (m_marcasVisiveis) {
        for (auto& marca : m_marcas) {
            if (!marca.imagem || marca.escala != monitor->m_scale) {
                marca.escala = monitor->m_scale;
                marca.imagem = fazerImagem(marca.caixa.size(), marca.escala, [&](cairo_t* cr) { desenharMarca(cr, marca); });
            }
            POR(marca.imagem, marca.caixa);
        }
    }

    if (m_seloVisivel) {
        if (!m_selo.imagem || m_selo.escala != monitor->m_scale) {
            m_selo.escala = monitor->m_scale;
            m_selo.imagem = fazerImagem(m_selo.caixa.size(), m_selo.escala, [&](cairo_t* cr) { desenharSelo(cr, m_selo); });
        }
        POR(m_selo.imagem, m_selo.caixa);
    }
}

eDecorationType CMarcas::getDecorationType() {
    return DECORATION_CUSTOM;
}

void CMarcas::updateWindow(PHLWINDOW) {
    conferirTamanho();
    damageEntire();
}

void CMarcas::damageEntire() {
    if (const auto JANELA = m_janela.lock(); validMapped(JANELA))
        g_pHyprRenderer->damageWindow(JANELA);
}

eDecorationLayer CMarcas::getDecorationLayer() {
    return DECORATION_LAYER_OVER; // acima da janela, abaixo dos menus dela
}

uint64_t CMarcas::getDecorationFlags() {
    return DECORATION_NON_SOLID;
}

std::string CMarcas::getDisplayName() {
    return "Dicionario";
}
