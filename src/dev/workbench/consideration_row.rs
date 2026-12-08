use bevy::asset::RenderAssetUsages;
use bevy::feathers::constants::size;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::colors::BLUE;
use super::inspector::{Inspector, InspectorDecisions, format_trace_value};
use super::widgets::{dim_mono_text, set_shown_if_changed, set_text_if_changed};
use crate::interval::Interval;
use crate::prelude::*;

const CURVE_PLOT_SIZE: Vec2 = Vec2::new(84.0, 28.0);

/// Image pixels per logical pixel, so the line stays sharp on scaled displays.
const CURVE_IMAGE_SCALE: f32 = 2.0;

/// Image pixels above and below the line, so a score of 0 or 1 isn't cut off.
const CURVE_IMAGE_PADDING: f32 = 3.0;

/// In image pixels.
const CURVE_LINE_THICKNESS: u32 = 2;

const CURVE_PLOT_BACKGROUND: Color = Color::srgba(1.0, 1.0, 1.0, 0.05);

const CURVE_DOT_SIZE: f32 = 6.0;

/// In raw input units.
const MIN_THRESHOLD_MARGIN: f32 = 0.5;

/// Name width in characters, so the scores line up.
const CONSIDERATION_NAME_COLUMNS: usize = 18;

/// A consideration's name, score and input, beside a plot of its curve.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct ConsiderationRow {
    behavior_index: usize,
    consideration_index: usize,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct ConsiderationText;

#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CurvePlot;

/// A threshold also plots `exiting`: its score while the behavior holds a slot.
#[derive(Component, Clone, Debug)]
pub(super) struct CurvePlotImages {
    entering: Handle<Image>,
    exiting: Option<Handle<Image>>,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct CurveDot;

pub(super) fn add_curve_plot_images(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    inspected_brain: Single<&Brain, With<Inspector>>,
    new_plots: Query<(Entity, &ChildOf), (With<CurvePlot>, Without<CurvePlotImages>)>,
    consideration_rows: Query<&ConsiderationRow>,
) {
    let behaviors = inspected_brain.definition().behaviors;
    for (plot, child_of) in &new_plots {
        let Some(consideration) = consideration_rows
            .get(child_of.parent())
            .ok()
            .and_then(|row| {
                behaviors
                    .get(row.behavior_index)?
                    .considerations()
                    .get(row.consideration_index)
            })
        else {
            continue;
        };
        let score_mapping = consideration.score_mapping();
        let span = choose_plotted_input_span(score_mapping);
        let mut add_curve_image = |side| {
            images.add(draw_curve_image(span, |raw| {
                consideration.score_raw_input(raw, side)
            }))
        };
        let entering = add_curve_image(ThresholdSide::Enter);
        let exiting = match score_mapping {
            ScoreMapping::Curve { .. } => None,
            ScoreMapping::Threshold { .. } => Some(add_curve_image(ThresholdSide::Exit)),
        };
        commands.entity(plot).insert((
            ImageNode::new(entering.clone()),
            CurvePlotImages { entering, exiting },
        ));
    }
}

/// Plots the exiting curve for a behavior that held a slot in the shown decision.
pub(super) fn refresh_consideration_rows(
    inspector_decisions: InspectorDecisions,
    consideration_rows: Query<(&ConsiderationRow, &Children)>,
    mut texts: Query<&mut Text, With<ConsiderationText>>,
    mut plots: Query<(&CurvePlotImages, &mut ImageNode, &Children)>,
    mut dots: Query<&mut Node, With<CurveDot>>,
) {
    let shown_decision = inspector_decisions.shown();
    let behaviors = shown_decision.brain().definition().behaviors;
    for (row, row_parts) in &consideration_rows {
        let Some(consideration) = behaviors
            .get(row.behavior_index)
            .and_then(|behavior| behavior.considerations().get(row.consideration_index))
        else {
            continue;
        };
        let behavior_explanation = shown_decision.explanation(row.behavior_index);
        let explanation = behavior_explanation
            .and_then(|explanation| explanation.considerations.get(row.consideration_index));
        let raw = explanation.and_then(|explanation| explanation.raw);
        let score = explanation.and_then(|explanation| explanation.score);
        let was_current = behavior_explanation.is_some_and(|explanation| explanation.is_current);
        for row_part in row_parts {
            if let Ok(mut text) = texts.get_mut(*row_part) {
                let description = describe_consideration(consideration.name(), score, raw);
                set_text_if_changed(&mut text, &description);
            } else if let Ok((plot_images, mut image_node, plot_parts)) = plots.get_mut(*row_part) {
                let shown_image = plot_images
                    .exiting
                    .as_ref()
                    .filter(|_| was_current)
                    .unwrap_or(&plot_images.entering);
                if image_node.image != *shown_image {
                    image_node.image = shown_image.clone();
                }
                let span = choose_plotted_input_span(consideration.score_mapping());
                for plot_part in plot_parts {
                    if let Ok(mut dot_node) = dots.get_mut(*plot_part) {
                        place_curve_dot(&mut dot_node, span, raw, score);
                    }
                }
            }
        }
    }
}

pub(super) fn consideration_row(behavior_index: usize, consideration_index: usize) -> impl Scene {
    let row = ConsiderationRow {
        behavior_index,
        consideration_index,
    };
    bsn! {
        ~{row}
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
        }
        Children [
            @dim_mono_text(size::EXTRA_SMALL_FONT)
            ConsiderationText
            Node {
                flex_grow: 1.0,
            }
            --
            CurvePlot
            Node {
                width: px(CURVE_PLOT_SIZE.x),
                height: px(CURVE_PLOT_SIZE.y),
                flex_shrink: 0.0,
            }
            BackgroundColor(CURVE_PLOT_BACKGROUND)
            Pickable::IGNORE
            Children [
                CurveDot
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    width: px(CURVE_DOT_SIZE),
                    height: px(CURVE_DOT_SIZE),
                    margin: UiRect::left(px(-CURVE_DOT_SIZE / 2.0)),
                    border_radius: BorderRadius::MAX,
                }
                BackgroundColor(Color::WHITE)
                Pickable::IGNORE
            ]
        ]
    }
}

/// A curve's range, or a threshold's points with a margin on each side.
fn choose_plotted_input_span(score_mapping: ScoreMapping) -> Interval {
    match score_mapping {
        ScoreMapping::Curve { range, .. } => range,
        ScoreMapping::Threshold { enter, exit } => {
            let low = enter.min(exit);
            let high = enter.max(exit);
            let margin = (high - low)
                .max(low.abs().max(high.abs()) * 0.5)
                .max(MIN_THRESHOLD_MARGIN);
            Interval::new(low - margin, high + margin)
        }
    }
}

fn describe_consideration(name: &str, score: Option<f32>, raw: Option<f32>) -> String {
    format!(
        "{name:<CONSIDERATION_NAME_COLUMNS$.CONSIDERATION_NAME_COLUMNS$}{:>5}\ninput {}",
        format_trace_value(score),
        format_trace_value(raw),
    )
}

/// A line from a score of 0 at the bottom to 1 at the top, broken where `score_at` is `None`.
fn draw_curve_image(span: Interval, score_at: impl Fn(f32) -> Option<f32>) -> Image {
    let size = (CURVE_PLOT_SIZE * CURVE_IMAGE_SCALE).as_uvec2();
    let mut image = Image::new_fill(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut previous_row = None;
    for column in 0..size.x {
        let raw = span.interpolate((column as f32 + 0.5) / size.x as f32);
        let Some(score) = score_at(raw) else {
            previous_row = None;
            continue;
        };
        let row = curve_image_row(score);
        let previous = previous_row.unwrap_or(row);
        let last_row = (row.max(previous) + CURVE_LINE_THICKNESS - 1).min(size.y - 1);
        // A step spans this column and the ones before it, as thick as a flat stretch.
        let first_column = column.saturating_sub(CURVE_LINE_THICKNESS - 1);
        for line_column in first_column..=column {
            for line_row in row.min(previous)..=last_row {
                image
                    .set_color_at(line_column, line_row, BLUE.bright)
                    .expect("curve line pixel lies inside its image");
            }
        }
        previous_row = Some(row);
    }
    image
}

/// The top image row of the curve line at `score`.
fn curve_image_row(score: f32) -> u32 {
    let line_span = CURVE_PLOT_SIZE.y * CURVE_IMAGE_SCALE
        - 2.0 * CURVE_IMAGE_PADDING
        - CURVE_LINE_THICKNESS as f32;
    (CURVE_IMAGE_PADDING + (1.0 - score.clamp(0.0, 1.0)) * line_span).round() as u32
}

fn place_curve_dot(dot_node: &mut Mut<Node>, span: Interval, raw: Option<f32>, score: Option<f32>) {
    let input_fraction = raw.and_then(|raw| span.normalize_clamped(raw));
    let (Some(input_fraction), Some(score)) = (input_fraction, score) else {
        set_shown_if_changed(dot_node, false);
        return;
    };
    set_shown_if_changed(dot_node, true);
    let line_center = curve_image_row(score) as f32 + CURVE_LINE_THICKNESS as f32 / 2.0;
    let left = percent(input_fraction * 100.0);
    let top = px(line_center / CURVE_IMAGE_SCALE - CURVE_DOT_SIZE / 2.0);
    if dot_node.left != left || dot_node.top != top {
        dot_node.left = left;
        dot_node.top = top;
    }
}
