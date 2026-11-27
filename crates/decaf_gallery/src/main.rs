use std::error::Error;

use catppuccin::{ColorName, PALETTE};
use decaf_palette::{RANGE, STEP, generate_shade};
use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

slint::include_modules!();

fn palettes() -> Vec<PaletteFlavor> {
	let mut palettes = Vec::new();
	for flavor in &PALETTE {
		let mut ramps = Vec::new();
		for color in flavor
			.colors
			.iter()
			.filter(|color| color.accent || color.name == ColorName::Base)
		{
			let samples = RANGE.step_by(STEP).count();
			let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new((samples * 2) as u32, 1);
			for (index, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
				// Duplicate the midpoint so the even-width texture keeps its exact center color.
				let sample = if index < samples { index } else { index - 1 };
				let step = sample as f64 * STEP as f64 / 2.0;
				let shade = generate_shade(color, step);
				let color =
					slint::Color::from_oklch(shade.l as f32, shade.c as f32, shade.h as f32, 1.0);
				*pixel = Rgba8Pixel::new(color.red(), color.green(), color.blue(), 255);
			}
			ramps.push(PaletteRamp {
				name: if color.accent {
					color.identifier()
				} else {
					"neutral"
				}
				.into(),
				texture: Image::from_rgba8(pixels),
			});
		}
		palettes.push(PaletteFlavor {
			name: flavor.name.to_string().into(),
			ramps: ModelRc::new(VecModel::from(ramps)),
		});
	}
	palettes
}

fn main() -> Result<(), Box<dyn Error>> {
	if std::env::var_os("SLINT_BACKEND").is_none() {
		slint::BackendSelector::new()
			.renderer_name("femtovg".into())
			.select()?;
	}
	let ui = MainWindow::new()?;
	ui.set_palettes(ModelRc::new(VecModel::from(palettes())));

	ui.run()?;

	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use slint::Model;

	#[test]
	fn gallery_contains_all_flavors_accents_and_neutrals() {
		let palettes = palettes();
		assert_eq!(palettes.len(), 4);
		for (palette, flavor) in palettes.iter().zip(&PALETTE) {
			assert_eq!(palette.name.as_str(), flavor.name.to_string());
			assert_eq!(palette.ramps.row_count(), 15);
			for (ramp, color) in palette.ramps.iter().zip(
				flavor
					.colors
					.iter()
					.filter(|color| color.accent || color.name == ColorName::Base),
			) {
				let pixels = ramp.texture.to_rgba8().unwrap();
				assert_eq!((pixels.width(), pixels.height()), (82, 1));
				assert!(pixels.as_slice().iter().all(|pixel| pixel.a == 255));
				let midpoint = if color.accent {
					color.oklch
				} else {
					catppuccin::Oklch {
						l: 0.5,
						..color.oklch
					}
				};
				let expected = slint::Color::from_oklch(
					midpoint.l as f32,
					midpoint.c as f32,
					midpoint.h as f32,
					1.0,
				);
				assert_eq!(
					pixels.as_slice()[40],
					Rgba8Pixel::new(expected.red(), expected.green(), expected.blue(), 255)
				);
				assert_eq!(pixels.as_slice()[40], pixels.as_slice()[41]);
			}
			assert_eq!(palette.ramps.row_data(14).unwrap().name.as_str(), "neutral");
		}
	}
}
