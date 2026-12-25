#pragma once

#define WLR_USE_UNSTABLE

#include <string>
#include <vector>

#include <hyprland/src/helpers/Color.hpp>
#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/render/Texture.hpp>
#include <hyprland/src/render/decorations/IHyprWindowDecoration.hpp>

inline HANDLE PHANDLE = nullptr;

enum class eLinha {
    NENHUMA,
    RETA,
    ONDULADA,
    PONTILHADA,
    TRACEJADA,
    DUPLA,
};

// Trecho marcado, em pixels lógicos contados do canto da janela.
struct SMarca {
    CBox                 caixa;
    int                  erro      = 0; // número do erro, devolvido no clique
    eLinha               linha     = eLinha::RETA;
    double               espessura = 3;
    CHyprColor           cor;
    CHyprColor           fundo;

    SP<Render::ITexture> imagem;
    double               escala = 0; // escala do monitor em que a imagem foi feita
};

enum class eConteudo {
    COMPLETO, // bolinha e "3 erros"
    NUMERO,   // bolinha e "3"
    BOLA,
};

// Aparência do selo, já com a opacidade nas cores.
struct SEstiloSelo {
    eConteudo  conteudo = eConteudo::COMPLETO;
    int        raio     = 0;
    CHyprColor bola, fundo, borda, letra;

    bool       operator==(const SEstiloSelo&) const = default;
};

// Selo "3 erros".
struct SSelo {
    CBox                 caixa;
    int                  erros = 0;
    SEstiloSelo          estilo;

    SP<Render::ITexture> imagem;
    double               escala = 0;
};

// Marcas de uma janela. O Hyprland chama draw() no mesmo quadro em que desenha
// a janela, então a marca não tem posição própria para atrasar: ela é sempre
// "posição atual da janela + deslocamento".
class CMarcas : public IHyprWindowDecoration {
  public:
    CMarcas(PHLWINDOW janela);
    virtual ~CMarcas() = default;

    // `lista`: o programa abre uma lista por cima do campo, que recebe o mouse no
    // lugar dele (a barra de endereço do Chromium).
    void   definir(std::vector<SMarca> marcas, SSelo selo, bool lista);
    bool   temLista() const;
    size_t quantas() const;

    // Some com os sublinhados até o app mandar as posições novas (o texto rolou
    // debaixo deles). Devolve false se não havia nada à vista.
    bool esconder();

    // `ponto` contado do canto da janela.
    bool                               noSelo(const Vector2D& ponto) const;
    const SMarca*                      marcaEm(const Vector2D& ponto) const;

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
    void                conferirTamanho();

    PHLWINDOWREF        m_janela;
    std::vector<SMarca> m_marcas;
    SSelo               m_selo;
    bool                m_marcasVisiveis = false;
    bool                m_seloVisivel    = false;
    bool                m_lista          = false;
    Vector2D            m_tamanho; // da janela, quando as marcas chegaram
};

std::string enderecoDe(const PHLWINDOW& janela);
void        avisar(const std::string& dados);
