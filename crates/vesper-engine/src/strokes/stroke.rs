// Imports
use super::bitmapimage::BitmapImage;
use super::brushstroke::BrushStroke;
use super::content::GeneratedContentImages;
use super::shapestroke::ShapeStroke;
use super::vectorimage::VectorImage;
use super::{Content, TextStroke};
use crate::Drawable;
use crate::Svg;
use crate::store::chrono_comp::StrokeLayer;
use p2d::bounding_volume::Aabb;
use serde::{Deserialize, Serialize};
use vesper_compose::shapes::Shapeable;
use vesper_compose::transform::Transformable;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename = "stroke")]
pub enum Stroke {
    #[serde(rename = "brushstroke")]
    BrushStroke(BrushStroke),
    #[serde(rename = "shapestroke")]
    ShapeStroke(ShapeStroke),
    #[serde(rename = "textstroke")]
    TextStroke(TextStroke),
    #[serde(rename = "vectorimage")]
    VectorImage(VectorImage),
    #[serde(rename = "bitmapimage")]
    BitmapImage(BitmapImage),
}

impl Content for Stroke {
    fn gen_svg(&self) -> Result<Svg, anyhow::Error> {
        match self {
            Stroke::BrushStroke(brushstroke) => brushstroke.gen_svg(),
            Stroke::ShapeStroke(shapestroke) => shapestroke.gen_svg(),
            Stroke::TextStroke(textstroke) => textstroke.gen_svg(),
            Stroke::VectorImage(vectorimage) => vectorimage.gen_svg(),
            Stroke::BitmapImage(bitmapimage) => bitmapimage.gen_svg(),
        }
    }

    fn gen_images(
        &self,
        viewport: Aabb,
        image_scale: f64,
    ) -> Result<GeneratedContentImages, anyhow::Error> {
        match self {
            Stroke::BrushStroke(brushstroke) => brushstroke.gen_images(viewport, image_scale),
            Stroke::ShapeStroke(shapestroke) => shapestroke.gen_images(viewport, image_scale),
            Stroke::TextStroke(textstroke) => textstroke.gen_images(viewport, image_scale),
            Stroke::VectorImage(vectorimage) => vectorimage.gen_images(viewport, image_scale),
            Stroke::BitmapImage(bitmapimage) => bitmapimage.gen_images(viewport, image_scale),
        }
    }

    fn draw_highlight(
        &self,
        cx: &mut impl piet::RenderContext,
        total_zoom: f64,
    ) -> anyhow::Result<()> {
        match self {
            Stroke::BrushStroke(brushstroke) => brushstroke.draw_highlight(cx, total_zoom),
            Stroke::ShapeStroke(shapestroke) => shapestroke.draw_highlight(cx, total_zoom),
            Stroke::TextStroke(textstroke) => textstroke.draw_highlight(cx, total_zoom),
            Stroke::VectorImage(vectorimage) => vectorimage.draw_highlight(cx, total_zoom),
            Stroke::BitmapImage(bitmapimage) => bitmapimage.draw_highlight(cx, total_zoom),
        }
    }

    fn update_geometry(&mut self) {
        match self {
            Stroke::BrushStroke(brushstroke) => brushstroke.update_geometry(),
            Stroke::ShapeStroke(shapestroke) => shapestroke.update_geometry(),
            Stroke::TextStroke(textstroke) => textstroke.update_geometry(),
            Stroke::VectorImage(vectorimage) => vectorimage.update_geometry(),
            Stroke::BitmapImage(bitmapimage) => bitmapimage.update_geometry(),
        }
    }
}

impl Drawable for Stroke {
    fn draw(&self, cx: &mut impl piet::RenderContext, image_scale: f64) -> anyhow::Result<()> {
        match self {
            Stroke::BrushStroke(brushstroke) => brushstroke.draw(cx, image_scale),
            Stroke::ShapeStroke(shapestroke) => shapestroke.draw(cx, image_scale),
            Stroke::TextStroke(textstroke) => textstroke.draw(cx, image_scale),
            Stroke::VectorImage(vectorimage) => vectorimage.draw(cx, image_scale),
            Stroke::BitmapImage(bitmapimage) => bitmapimage.draw(cx, image_scale),
        }
    }

    fn draw_to_cairo(&self, cx: &cairo::Context, image_scale: f64) -> anyhow::Result<()> {
        match self {
            Stroke::BrushStroke(brushstroke) => brushstroke.draw_to_cairo(cx, image_scale),
            Stroke::ShapeStroke(shapestroke) => shapestroke.draw_to_cairo(cx, image_scale),
            Stroke::TextStroke(textstroke) => textstroke.draw_to_cairo(cx, image_scale),
            Stroke::VectorImage(vectorimage) => vectorimage.draw_to_cairo(cx, image_scale),
            Stroke::BitmapImage(bitmapimage) => bitmapimage.draw_to_cairo(cx, image_scale),
        }
    }
}

impl Shapeable for Stroke {
    fn bounds(&self) -> Aabb {
        match self {
            Self::BrushStroke(brushstroke) => brushstroke.bounds(),
            Self::ShapeStroke(shapestroke) => shapestroke.bounds(),
            Self::TextStroke(textstroke) => textstroke.bounds(),
            Self::VectorImage(vectorimage) => vectorimage.bounds(),
            Self::BitmapImage(bitmapimage) => bitmapimage.bounds(),
        }
    }

    fn hitboxes(&self) -> Vec<Aabb> {
        match self {
            Self::BrushStroke(brushstroke) => brushstroke.hitboxes(),
            Self::ShapeStroke(shapestroke) => shapestroke.hitboxes(),
            Self::TextStroke(textstroke) => textstroke.hitboxes(),
            Self::VectorImage(vectorimage) => vectorimage.hitboxes(),
            Self::BitmapImage(bitmapimage) => bitmapimage.hitboxes(),
        }
    }

    fn outline_path(&self) -> kurbo::BezPath {
        match self {
            Self::BrushStroke(brushstroke) => brushstroke.outline_path(),
            Self::ShapeStroke(shapestroke) => shapestroke.outline_path(),
            Self::TextStroke(textstroke) => textstroke.outline_path(),
            Self::VectorImage(vectorimage) => vectorimage.outline_path(),
            Self::BitmapImage(bitmapimage) => bitmapimage.outline_path(),
        }
    }
}

impl Transformable for Stroke {
    fn translate(&mut self, offset: na::Vector2<f64>) {
        match self {
            Self::BrushStroke(brushstroke) => {
                brushstroke.translate(offset);
            }
            Self::ShapeStroke(shapestroke) => {
                shapestroke.translate(offset);
            }
            Self::TextStroke(textstroke) => {
                textstroke.translate(offset);
            }
            Self::VectorImage(vectorimage) => {
                vectorimage.translate(offset);
            }
            Self::BitmapImage(bitmapimage) => {
                bitmapimage.translate(offset);
            }
        }
    }

    fn rotate(&mut self, angle: f64, center: na::Point2<f64>) {
        match self {
            Self::BrushStroke(brushstroke) => {
                brushstroke.rotate(angle, center);
            }
            Self::ShapeStroke(shapestroke) => {
                shapestroke.rotate(angle, center);
            }
            Self::TextStroke(textstroke) => {
                textstroke.rotate(angle, center);
            }
            Self::VectorImage(vectorimage) => {
                vectorimage.rotate(angle, center);
            }
            Self::BitmapImage(bitmapimage) => {
                bitmapimage.rotate(angle, center);
            }
        }
    }

    fn scale(&mut self, scale: na::Vector2<f64>) {
        match self {
            Self::BrushStroke(brushstroke) => {
                brushstroke.scale(scale);
            }
            Self::ShapeStroke(shapestroke) => {
                shapestroke.scale(scale);
            }
            Self::TextStroke(textstroke) => {
                textstroke.scale(scale);
            }
            Self::VectorImage(vectorimage) => {
                vectorimage.scale(scale);
            }
            Self::BitmapImage(bitmapimage) => {
                bitmapimage.scale(scale);
            }
        }
    }
}

impl Stroke {
    /// The default offset in surface coords when importing a stroke.
    pub const IMPORT_OFFSET_DEFAULT: na::Vector2<f64> = na::vector![32.0, 32.0];

    pub fn extract_default_layer(&self) -> StrokeLayer {
        match self {
            Stroke::BrushStroke(_) => StrokeLayer::UserLayer(0),
            Stroke::ShapeStroke(_) => StrokeLayer::UserLayer(0),
            Stroke::TextStroke(_) => StrokeLayer::UserLayer(0),
            Stroke::VectorImage(_) | Stroke::BitmapImage(_) => StrokeLayer::Image,
        }
    }

    /// Invert the brightness of all colors of the stroke.
    ///
    /// Returns true if the stroke was modified and needs to update its rendering.
    pub fn set_to_inverted_brightness_color(&mut self) -> bool {
        match self {
            Stroke::BrushStroke(brush_stroke) => {
                if let Some(color) = brush_stroke.style.stroke_color() {
                    brush_stroke
                        .style
                        .set_stroke_color(color.to_inverted_brightness_color());
                }

                if let Some(color) = brush_stroke.style.fill_color() {
                    brush_stroke
                        .style
                        .set_fill_color(color.to_inverted_brightness_color());
                }

                true
            }
            Stroke::ShapeStroke(shape_stroke) => {
                if let Some(color) = shape_stroke.style.stroke_color() {
                    shape_stroke
                        .style
                        .set_stroke_color(color.to_inverted_brightness_color());
                }

                if let Some(color) = shape_stroke.style.fill_color() {
                    shape_stroke
                        .style
                        .set_fill_color(color.to_inverted_brightness_color());
                }

                true
            }
            Stroke::TextStroke(text_stroke) => {
                text_stroke.text_style.color =
                    text_stroke.text_style.color.to_inverted_brightness_color();

                true
            }
            Stroke::VectorImage(_) => false,
            Stroke::BitmapImage(_) => false,
        }
    }

    /// Set all colors of the stroke to their darkest variant.
    ///
    /// Returns true if the stroke was modified and needs to update its rendering.
    pub fn set_to_darkest_color(&mut self) -> bool {
        match self {
            Stroke::BrushStroke(brush_stroke) => {
                if let Some(color) = brush_stroke.style.stroke_color() {
                    brush_stroke
                        .style
                        .set_stroke_color(color.to_darkest_color());
                }

                if let Some(color) = brush_stroke.style.fill_color() {
                    brush_stroke.style.set_fill_color(color.to_darkest_color());
                }

                true
            }
            Stroke::ShapeStroke(shape_stroke) => {
                if let Some(color) = shape_stroke.style.stroke_color() {
                    shape_stroke
                        .style
                        .set_stroke_color(color.to_darkest_color());
                }

                if let Some(color) = shape_stroke.style.fill_color() {
                    shape_stroke.style.set_fill_color(color.to_darkest_color());
                }

                true
            }
            Stroke::TextStroke(text_stroke) => {
                text_stroke.text_style.color = text_stroke.text_style.color.to_darkest_color();

                true
            }
            Stroke::VectorImage(_) => false,
            Stroke::BitmapImage(_) => false,
        }
    }
}
