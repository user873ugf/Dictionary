#include "marcas.hpp"

#include <algorithm>

#include <hyprland/src/desktop/view/WLSurface.hpp>
#include <hyprland/src/desktop/view/window/Window.hpp>
#include <hyprland/src/desktop/view/window/WindowBackend.hpp>
#include <hyprland/src/layout/LayoutManager.hpp>
#include <hyprland/src/layout/supplementary/DragController.hpp>
#include <hyprland/src/render/Renderer.hpp>
#include <hyprland/src/render/WindowRenderPresentation.hpp>
#include <hyprland/src/render/pass/RectPassElement.hpp>

using namespace Desktop::View;

static constexpr double ESPESSURA = 2.0;

static bool redimensionandoComMouse() {
    const auto& ARRASTE = g_layoutManager->dragController();
    return ARRASTE->target() && ARRASTE->mode() == MBIND_RESIZE;
}

CMarcas::CMarcas(PHLWINDOW janela) : IHyprWindowDecoration(janela), m_janela(janela) {}

void CMarcas::definir(std::vector<SMarca> marcas) {
    m_marcas = std::move(marcas);
    damageEntire();
}

size_t CMarcas::quantas() const {
    return m_marcas.size();
}

SDecorationPositioningInfo CMarcas::getPositioningInfo() {
    // Não reserva espaço: a janela fica do mesmo tamanho com ou sem marcas.
    SDecorationPositioningInfo info;
    info.policy = DECORATION_POSITION_ABSOLUTE;
    return info;
}

void CMarcas::onPositioningReply(const SDecorationPositioningReply&) {}

void CMarcas::draw(Render::CRenderContext& ctx, PHLMONITOR monitor, float const& a, const Render::SWindowRenderPresentation& apresentacao) {
    const auto JANELA = m_janela.lock();
    if (!validMapped(JANELA) || !monitor || m_marcas.empty())
        return;

    const auto     POSICAO   = JANELA->position(IGeometric::GEOMETRIC_CURRENT) + apresentacao.workspaceOffset + apresentacao.floatingOffset - monitor->m_position;
    const auto     TAMANHO   = JANELA->size(IGeometric::GEOMETRIC_CURRENT);
    const auto     INFORMADO = JANELA->backend().reportedSize();
    const CBox     AREA      = {POSICAO, TAMANHO};

    // O Hyprland desenha o conteúdo sem esticar, menos num caso: quando a janela
    // cresce e o programa ainda não redesenhou no tamanho novo. Aí a marca
    // estica igual (mesma regra de CSurfacePassElement::getTexBox).
    const auto SUPERFICIE = JANELA->wlSurface();
    Vector2D   escala     = {1, 1};
    if (SUPERFICIE && SUPERFICIE->small() && !SUPERFICIE->m_fillIgnoreSmall && !redimensionandoComMouse() && INFORMADO.x > 0 && INFORMADO.y > 0)
        escala = TAMANHO / INFORMADO;

    for (const auto& marca : m_marcas) {
        const auto& C     = marca.caixa;
        CBox        linha = {POSICAO.x + C.x * escala.x, POSICAO.y + (C.y + C.h) * escala.y - ESPESSURA, C.w * escala.x, ESPESSURA};
        linha             = linha.intersection(AREA);
        if (linha.w < 1 || linha.h < 1)
            continue;

        CRectPassElement::SRectData dados;
        dados.box   = linha.scale(monitor->m_scale).round();
        dados.color = marca.cor.modifyA(marca.cor.a * a);
        g_pHyprRenderer->addPassElement(ctx, makeUnique<CRectPassElement>(dados));
    }
}

eDecorationType CMarcas::getDecorationType() {
    return DECORATION_CUSTOM;
}

void CMarcas::updateWindow(PHLWINDOW) {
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
