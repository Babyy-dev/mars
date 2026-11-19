#include "picturematerial.h"

#include <QSGMaterialShader>
#include <QSGTexture>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>

namespace {

constexpr int kMostTaps = 4;
constexpr double kShrinkBeforeAveraging = 1.5;

struct Uniforms {
    std::array<float, 16> matrix;
    float opacity;
    float radius;
    float clipRadius;
    float taps;
    std::array<float, 2> size;
    std::array<float, 2> band;
    std::array<float, 4> clip;
    std::array<float, 4> tint;
    std::array<float, 2> pixelStep;
    float split;
};

class PictureShader : public QSGMaterialShader
{
public:
    PictureShader()
    {
        setShaderFileName(VertexStage, QStringLiteral(":/shaders/picture.vert.qsb"));
        setShaderFileName(FragmentStage, QStringLiteral(":/shaders/picture.frag.qsb"));
    }

    bool updateUniformData(RenderState &state, QSGMaterial *newMaterial, QSGMaterial *) override
    {
        const auto *material = static_cast<PictureMaterial *>(newMaterial);
        const PictureShape &shape = material->shape;
        Uniforms uniforms{};
        std::memcpy(uniforms.matrix.data(), state.combinedMatrix().constData(),
                    sizeof uniforms.matrix);
        uniforms.opacity = state.opacity();
        uniforms.radius = float(shape.radius);
        uniforms.clipRadius = float(shape.clipRadius);
        uniforms.taps = float(shape.taps);
        uniforms.size = {float(shape.size.width()), float(shape.size.height())};
        uniforms.band = {float(shape.band.x()), float(shape.band.y())};
        uniforms.clip = {float(shape.clip.x()), float(shape.clip.y()), float(shape.clip.width()),
                         float(shape.clip.height())};
        const float alpha = float(shape.tint.alphaF());
        uniforms.tint = {float(shape.tint.redF()) * alpha, float(shape.tint.greenF()) * alpha,
                         float(shape.tint.blueF()) * alpha, alpha};
        uniforms.pixelStep = {float(shape.pixelStep.x()), float(shape.pixelStep.y())};
        uniforms.split = float(shape.split);
        QByteArray *buffer = state.uniformData();
        std::memcpy(buffer->data(), &uniforms, sizeof uniforms);
        return true;
    }

    void updateSampledImage(RenderState &state, int binding, QSGTexture **texture,
                            QSGMaterial *newMaterial, QSGMaterial *) override
    {
        if (binding != 1)
            return;
        auto *material = static_cast<PictureMaterial *>(newMaterial);
        if (material->texture)
            material->texture->commitTextureOperations(state.rhi(), state.resourceUpdateBatch());
        *texture = material->texture;
    }
};

}

int PictureShape::tapsFor(double texelsPerPixel)
{
    if (texelsPerPixel < kShrinkBeforeAveraging)
        return 1;
    return std::clamp(int(std::ceil(texelsPerPixel)), 2, kMostTaps);
}

PictureMaterial::PictureMaterial() { setFlag(Blending); }

QSGMaterialType *PictureMaterial::type() const
{
    static QSGMaterialType kind;
    return &kind;
}

QSGMaterialShader *PictureMaterial::createShader(QSGRendererInterface::RenderMode) const
{
    return new PictureShader;
}

int PictureMaterial::compare(const QSGMaterial *other) const
{
    const auto *picture = static_cast<const PictureMaterial *>(other);
    if (picture->texture != texture)
        return picture->texture < texture ? -1 : 1;
    return this == other ? 0 : 1;
}
