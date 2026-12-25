#pragma once

#define WLR_USE_UNSTABLE

#include <string>
#include <vector>

#include <hyprland/src/helpers/Color.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/render/decorations/IHyprWindowDecoration.hpp>

inline HANDLE PHANDLE = nullptr;

// Trecho a sublinhar, em pixels lógicos contados do canto da janela.
struct SMarca {
    CBox       caixa;
    CHyprColor cor;
};

// Sublinhados de uma janela. O Hyprland chama draw() no mesmo quadro em que
// desenha a janela, então a marca não tem posição própria para atrasar: ela é
// sempre "posição atual da janela + deslocamento".
class CMarcas : public IHyprWindowDecoration {
  public:
    CMarcas(PHLWINDOW janela);
    virtual ~CMarcas() = default;

    void                               definir(std::vector<SMarca> marcas);
    size_t                             quantas() const;

    virtual SDecorationPositioningInfo getPositioningInfo() override;
    virtual void                       onPositioningReply(const SDecorationPositioningReply& reply) override;
    virtual void     draw(Render::CRenderContext& ctx, PHLMONITOR monitor, float const& a, const Render::SWindowRenderPresentation& apresentacao) override;
    virtual eDecorationType  getDecorationType() override;
    virtual void             updateWindow(PHLWINDOW) override;
    virtual void             damageEntire() override;
    virtual eDecorationLayer getDecorationLayer() override;
    virtual uint64_t         getDecorationFlags() override;
    virtual std::string      getDisplayName() override;

  private:
    PHLWINDOWREF        m_janela;
    std::vector<SMarca> m_marcas;
};
