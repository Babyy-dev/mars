#include "roundedboxmaterial.h"

#include <QSGMaterialShader>
#include <cstring>

namespace {

constexpr int kFloatsPerVertex = 19;
static_assert(sizeof(RoundedBoxVertex) == kFloatsPerVertex * sizeof(float));

constexpr std::size_t kMatrixBytes = 16 * sizeof(float);

class RoundedBoxShader : public QSGMaterialShader
{
public:
    RoundedBoxShader()
    {
        setShaderFileName(VertexStage, QStringLiteral(":/shaders/roundedbox.vert.qsb"));
        setShaderFileName(FragmentStage, QStringLiteral(":/shaders/roundedbox.frag.qsb"));
    }

    bool updateUniformData(RenderState &state, QSGMaterial *, QSGMaterial *) override
    {
        char *buffer = state.uniformData()->data();
        if (state.isMatrixDirty())
            std::memcpy(buffer, state.combinedMatrix().constData(), kMatrixBytes);
        if (state.isOpacityDirty()) {
            const float opacity = state.opacity();
            std::memcpy(buffer + kMatrixBytes, &opacity, sizeof opacity);
        }
        return state.isMatrixDirty() || state.isOpacityDirty();
    }
};

}

RoundedBoxMaterial::RoundedBoxMaterial() { setFlag(Blending); }

QSGMaterialType *RoundedBoxMaterial::type() const
{
    static QSGMaterialType kind;
    return &kind;
}

QSGMaterialShader *RoundedBoxMaterial::createShader(QSGRendererInterface::RenderMode) const
{
    return new RoundedBoxShader;
}

int RoundedBoxMaterial::compare(const QSGMaterial *) const { return 0; }

const QSGGeometry::AttributeSet &RoundedBoxMaterial::attributes()
{
    using Attribute = QSGGeometry::Attribute;
    static const std::array<Attribute, 7> kLayout{
        Attribute::createWithAttributeType(0, 2, QSGGeometry::FloatType,
                                           QSGGeometry::PositionAttribute),
        Attribute::createWithAttributeType(1, 2, QSGGeometry::FloatType,
                                           QSGGeometry::TexCoordAttribute),
        Attribute::createWithAttributeType(2, 2, QSGGeometry::FloatType,
                                           QSGGeometry::TexCoord1Attribute),
        Attribute::createWithAttributeType(3, 4, QSGGeometry::FloatType,
                                           QSGGeometry::TexCoord2Attribute),
        Attribute::createWithAttributeType(4, 4, QSGGeometry::FloatType,
                                           QSGGeometry::ColorAttribute),
        Attribute::createWithAttributeType(5, 4, QSGGeometry::FloatType,
                                           QSGGeometry::UnknownAttribute),
        Attribute::createWithAttributeType(6, 1, QSGGeometry::FloatType,
                                           QSGGeometry::UnknownAttribute),
    };
    static const QSGGeometry::AttributeSet kSet{int(kLayout.size()), int(sizeof(RoundedBoxVertex)),
                                                kLayout.data()};
    return kSet;
}
