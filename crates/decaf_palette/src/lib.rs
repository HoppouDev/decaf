use std::io::{self, Write};
use std::ops::RangeInclusive;

use catppuccin::{Color, ColorName, Oklch, PALETTE};
use palette::{LinSrgb, Srgb, convert::FromColorUnclamped};

pub const STEP: usize = 25;
pub const RANGE: RangeInclusive<u32> = 0..=1000;
pub const MIDPOINT: u32 = 500;

fn gray_srgb(lightness: f64) -> f64 {
	let linear = lightness.powi(3);
	Srgb::<f64>::from_linear(LinSrgb::new(linear, linear, linear)).red
}

fn gray_lightness(value: f64) -> f64 {
	Srgb::new(value, value, value)
		.into_linear::<f64>()
		.red
		.cbrt()
}

/// Shift a neutral by about seven sRGB levels, preserving its OKLCH hue and chroma.
pub fn neutral_outline(shade: Oklch, dark: bool) -> Oklch {
	let offset = if dark { 7.0 / 255.0 } else { -7.0 / 255.0 };
	Oklch {
		l: gray_lightness((gray_srgb(shade.l) + offset).clamp(0.0, 1.0)),
		..shade
	}
}

fn in_srgb_gamut(color: Oklch) -> bool {
	let rgb = LinSrgb::from_color_unclamped(palette::Oklch::new(color.l, color.c, color.h));
	// Allow conversion roundoff at the black and white endpoints.
	[rgb.red, rgb.green, rgb.blue]
		.into_iter()
		.all(|channel| (-1e-7..=1.0 + 1e-7).contains(&channel))
}

/// Generate a fractional shade from 0 to 1000, preserving hue and non-accent chroma.
pub fn generate_shade(color: &Color, step: impl Into<f64>) -> Oklch {
	let step = step.into();
	assert!(
		(0.0..=1000.0).contains(&step),
		"shade must be between 0 and 1000"
	);
	let base = color.oklch;
	let amount = (step - f64::from(MIDPOINT)).abs() / f64::from(MIDPOINT);
	let center_lightness = if color.accent { base.l } else { 0.5 };
	let mut shade = Oklch {
		l: if step <= f64::from(MIDPOINT) {
			center_lightness + (1.0 - center_lightness) * amount
		} else {
			// Space dark shades in display RGB to avoid duplicates after 8-bit rounding.
			gray_lightness(gray_srgb(center_lightness) * (1.0 - amount))
		},
		..base
	};
	if color.accent {
		shade.c *= 1.0 - amount;
		if !in_srgb_gamut(shade) {
			// Reduce chroma instead of clipping RGB channels, which would shift the hue.
			let (mut low, mut high) = (0.0, shade.c);
			for _ in 0..24 {
				shade.c = (low + high) / 2.0;
				if in_srgb_gamut(shade) {
					low = shade.c;
				} else {
					high = shade.c;
				}
			}
			shade.c = low;
		}
	}
	shade
}

/// Write all four flavors as Slint color properties.
pub fn write_palette(mut output: impl Write) -> io::Result<()> {
	writeln!(output, "export global Catppuccin {{")?;
	for flavor in &PALETTE {
		let ramps = flavor
			.colors
			.iter()
			.filter(|color| color.accent || color.name == ColorName::Base);
		for color in ramps {
			let name = if color.accent {
				color.identifier()
			} else {
				"neutral"
			};
			let outline = (!color.accent).then_some(("neutral-outline", true));
			for (name, outlined) in std::iter::once((name, false)).chain(outline) {
				for step in RANGE.step_by(STEP) {
					let shade = generate_shade(color, step);
					let shade = if outlined {
						neutral_outline(shade, flavor.dark)
					} else {
						shade
					};
					writeln!(
						output,
						"    out property <color> {}-{name}-{step}: oklch({:.10}, {:.10}, {:.10});",
						flavor.identifier(),
						shade.l,
						shade.c,
						shade.h,
					)?;
				}
			}
		}
	}
	writeln!(output, "}}")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn neutral_outlines_shift_lightness_in_both_modes_without_losing_the_tint() {
		for flavor in &PALETTE {
			for step in RANGE.step_by(STEP) {
				let shade = generate_shade(&flavor.colors.base, step);
				for dark in [false, true] {
					let outline = neutral_outline(shade, dark);
					let expected = (gray_srgb(shade.l) + if dark { 7.0 } else { -7.0 } / 255.0)
						.clamp(0.0, 1.0);
					assert!((gray_srgb(outline.l) - expected).abs() < 1e-12);
					assert_eq!((outline.c, outline.h), (shade.c, shade.h));
				}
			}
		}
	}

	#[test]
	fn fractional_shades_are_not_rounded_to_integer_steps() {
		let color = &PALETTE.mocha.colors.base;
		let shade = generate_shade(color, 12.5);
		assert!((shade.l - 0.9875).abs() < 1e-12);
		assert_ne!(shade, generate_shade(color, 12));
		assert_ne!(shade, generate_shade(color, 13));
		assert_eq!(shade.c, color.oklch.c);
		assert_eq!(shade.h, color.oklch.h);
	}

	#[test]
	fn all_ramps_preserve_hue_and_only_accents_vary_chroma() {
		for flavor in &PALETTE {
			for color in flavor {
				let base = color.oklch;
				if color.accent {
					assert_eq!(generate_shade(color, MIDPOINT), base);
				} else {
					assert_eq!(generate_shade(color, MIDPOINT).l, 0.5);
				}
				let mut previous_lightness = 1.0;
				for step in RANGE.step_by(STEP) {
					let shade = generate_shade(color, step);
					assert_eq!(shade.h, base.h);
					if color.accent {
						assert!((0.0..=base.c).contains(&shade.c));
						assert!(in_srgb_gamut(shade));
					} else {
						assert_eq!(shade.c, base.c);
					}
					assert!(shade.l <= previous_lightness);
					previous_lightness = shade.l;
				}
				let c = if color.accent { 0.0 } else { base.c };
				assert_eq!(generate_shade(color, 0), Oklch { l: 1.0, c, ..base });
				assert_eq!(generate_shade(color, 1000), Oklch { l: 0.0, c, ..base });
			}
		}
	}

	#[test]
	fn lightness_is_evenly_spaced_in_the_light_half() {
		for flavor in &PALETTE {
			for color in flavor {
				let mut previous_lightness = generate_shade(color, 0).l;
				let spacing = (previous_lightness - generate_shade(color, MIDPOINT).l) / 20.0;
				for step in (0..=MIDPOINT).step_by(STEP).skip(1) {
					let lightness = generate_shade(color, step).l;
					assert!((previous_lightness - lightness - spacing).abs() < 1e-12);
					previous_lightness = lightness;
				}
			}
		}
	}

	#[test]
	fn darkest_shades_remain_distinct_in_slint() {
		for flavor in &PALETTE {
			for color in flavor
				.colors
				.iter()
				.filter(|color| color.accent || color.name == ColorName::Base)
			{
				let mut previous: Option<slint::Color> = None;
				for step in (900..=1000).step_by(STEP) {
					let shade = generate_shade(color, step);
					let rendered = slint::Color::from_oklch(
						shade.l as f32,
						shade.c as f32,
						shade.h as f32,
						1.0,
					);
					if let Some(previous) = previous {
						let difference = [
							previous.red().abs_diff(rendered.red()),
							previous.green().abs_diff(rendered.green()),
							previous.blue().abs_diff(rendered.blue()),
						]
						.into_iter()
						.max()
						.unwrap();
						assert!(
							difference >= 3,
							"{} {} {step}: {previous:?} -> {rendered:?}",
							flavor.identifier(),
							color.identifier()
						);
					}
					previous = Some(rendered);
				}
			}
		}
	}

	#[test]
	fn neutrals_preserve_chroma_even_outside_srgb_gamut() {
		let color = Color {
			oklch: Oklch {
				l: 0.5,
				c: 1.0,
				h: 30.0,
			},
			..PALETTE.mocha.colors.base
		};
		for step in RANGE.step_by(STEP) {
			let shade = generate_shade(&color, step);
			assert_eq!(shade.c, color.oklch.c);
			assert_eq!(shade.h, color.oklch.h);
		}
	}

	#[test]
	fn accents_reduce_chroma_to_fit_srgb_without_changing_hue_or_lightness() {
		let color = Color {
			oklch: Oklch {
				l: 0.5,
				c: 1.0,
				h: 30.0,
			},
			..PALETTE.mocha.colors.blue
		};
		assert!(!in_srgb_gamut(color.oklch));
		let shade = generate_shade(&color, MIDPOINT);
		assert!(in_srgb_gamut(shade));
		assert!(shade.c > 0.0 && shade.c < color.oklch.c);
		assert_eq!(shade.h, color.oklch.h);
		assert_eq!(shade.l, color.oklch.l);
	}

	#[test]
	fn output_contains_accent_neutral_and_outline_ramps_per_flavor() {
		let mut output = Vec::new();
		write_palette(&mut output).unwrap();
		let output = String::from_utf8(output).unwrap();
		let mut lines = output.lines();
		assert_eq!(lines.next(), Some("export global Catppuccin {"));
		for flavor in &PALETTE {
			for name in [
				"rosewater",
				"flamingo",
				"pink",
				"mauve",
				"red",
				"maroon",
				"peach",
				"yellow",
				"green",
				"teal",
				"sky",
				"sapphire",
				"blue",
				"lavender",
				"neutral",
				"neutral-outline",
			] {
				for step in RANGE.step_by(STEP) {
					let prefix = format!(
						"    out property <color> {}-{name}-{step}: oklch(",
						flavor.identifier()
					);
					assert!(lines.next().unwrap().starts_with(&prefix), "{prefix}");
				}
			}
			let base = flavor.colors.base.oklch;
			assert!(output.contains(&format!(
				"{}-neutral-500: oklch({:.10}, {:.10}, {:.10});",
				flavor.identifier(),
				0.5,
				base.c,
				base.h,
			)));
			let outline = neutral_outline(Oklch { l: 0.5, ..base }, flavor.dark);
			assert!(output.contains(&format!(
				"{}-neutral-outline-500: oklch({:.10}, {:.10}, {:.10});",
				flavor.identifier(),
				outline.l,
				outline.c,
				outline.h,
			)));
		}
		assert_eq!(lines.next(), Some("}"));
		assert_eq!(lines.next(), None);
	}

	#[test]
	#[should_panic(expected = "shade must be between 0 and 1000")]
	fn rejects_out_of_range_shade() {
		generate_shade(&PALETTE.mocha.colors.blue, 1001);
	}
}
