use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use catppuccin::{ColorName, Flavor, Oklch, PALETTE, Rgb};
use decaf_palette::{RANGE, STEP, generate_shade, neutral_outline};
use slint::wgpu_30::{WGPUConfiguration, WGPUSettings, wgpu};
use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

slint::include_modules!();

fn theme_palette(flavor: &Flavor) -> ThemePalette {
	fn color(rgb: Rgb) -> slint::Color {
		slint::Color::from_rgb_u8(rgb.r, rgb.g, rgb.b)
	}

	let colors = &flavor.colors;
	ThemePalette {
		dark: flavor.dark,
		crust: color(colors.crust.rgb),
		mantle: color(colors.mantle.rgb),
		base: color(colors.base.rgb),
		// 40% of the way from base to surface0.
		raised: color(colors.base.rgb).mix(&color(colors.surface0.rgb), 0.6),
		surface0: color(colors.surface0.rgb),
		surface1: color(colors.surface1.rgb),
		surface2: color(colors.surface2.rgb),
		overlay0: color(colors.overlay0.rgb),
		overlay1: color(colors.overlay1.rgb),
		overlay2: color(colors.overlay2.rgb),
		subtext0: color(colors.subtext0.rgb),
		subtext1: color(colors.subtext1.rgb),
		text: color(colors.text.rgb),
		accent: color(colors.mauve.rgb),
		blue: color(colors.blue.rgb),
		green: color(colors.green.rgb),
		yellow: color(colors.yellow.rgb),
		red: color(colors.red.rgb),
	}
}

fn rgba_pixel(shade: Oklch) -> Rgba8Pixel {
	let color = slint::Color::from_oklch(shade.l as f32, shade.c as f32, shade.h as f32, 1.0);
	Rgba8Pixel::new(color.red(), color.green(), color.blue(), 255)
}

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
			let mut outline = (!color.accent)
				.then(|| SharedPixelBuffer::<Rgba8Pixel>::new((samples * 2) as u32, 1));
			for (index, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
				// Duplicate the midpoint so the even-width texture keeps its exact center color.
				let sample = if index < samples { index } else { index - 1 };
				let step = sample as f64 * STEP as f64 / 2.0;
				let shade = generate_shade(color, step);
				*pixel = rgba_pixel(shade);
				if let Some(outline) = &mut outline {
					outline.make_mut_slice()[index] =
						rgba_pixel(neutral_outline(shade, flavor.dark));
				}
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
			if let Some(outline) = outline {
				ramps.push(PaletteRamp {
					name: "outline".into(),
					texture: Image::from_rgba8(outline),
				});
			}
		}
		palettes.push(PaletteFlavor {
			name: flavor.name.to_string().into(),
			theme: theme_palette(flavor),
			ramps: ModelRc::new(VecModel::from(ramps)),
		});
	}
	palettes
}

fn main() -> Result<(), Box<dyn Error>> {
	let mut selector = decaf_ui::frame::with_frame(slint::BackendSelector::new());
	if std::env::var_os("SLINT_BACKEND").is_none() {
		let mut settings = WGPUSettings::default();
		settings.backends = wgpu::Backends::VULKAN;
		selector = selector
			.renderer_name("skia-wgpu".into())
			.require_wgpu_30(WGPUConfiguration::Automatic(settings));
	}
	selector.select()?;
	let ui = MainWindow::new()?;
	decaf_ui::bind_frame!(ui);
	ui.set_palettes(ModelRc::new(VecModel::from(palettes())));
	let _dock = decaf_ui::bind_dock!(ui, GalleryPanelWindow);

	// Made on first use and kept: closing it only hides it.
	let about = Rc::new(RefCell::new(None::<AboutWindow>));
	let weak = ui.as_weak();
	ui.on_show_about(move || {
		let (about, weak) = (about.clone(), weak.clone());
		// A window opened within another window's callback is not mapped.
		slint::Timer::single_shot(Duration::ZERO, move || {
			let Some(ui) = weak.upgrade() else { return };
			if let Err(error) = show_about(&about, &ui) {
				eprintln!("Could not open the about window: {error}");
			}
		});
	});

	ui.run()?;

	Ok(())
}

/// Shows the about window in the main window's palette, making it the first time.
fn show_about(
	about: &RefCell<Option<AboutWindow>>,
	ui: &MainWindow,
) -> Result<(), slint::PlatformError> {
	let mut about = about.borrow_mut();
	if about.is_none() {
		let window = AboutWindow::new()?;
		decaf_ui::bind_frame!(window);
		window.set_version(env!("CARGO_PKG_VERSION").into());
		*about = Some(window);
	}
	let window = about.as_ref().expect("made above");
	let (theme, own) = (ui.global::<Theme>(), window.global::<Theme>());
	own.set_palette(theme.get_palette());
	own.set_density(theme.get_density());
	window.show()
}

#[cfg(test)]
mod tests {
	use super::*;
	use slint::Model;

	#[test]
	fn gallery_contains_all_flavors_accents_neutrals_and_outlines() {
		let palettes = palettes();
		assert_eq!(palettes.len(), 4);
		for (palette, flavor) in palettes.iter().zip(&PALETTE) {
			assert_eq!(palette.name.as_str(), flavor.name.to_string());
			assert_eq!(palette.theme.dark, flavor.dark);
			let base = flavor.colors.base.rgb;
			assert_eq!(
				palette.theme.base,
				slint::Color::from_rgb_u8(base.r, base.g, base.b)
			);
			assert_eq!(palette.ramps.row_count(), 16);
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
			let outline = palette.ramps.row_data(15).unwrap();
			assert_eq!(outline.name.as_str(), "outline");
			let pixels = outline.texture.to_rgba8().unwrap();
			assert_eq!((pixels.width(), pixels.height()), (82, 1));
			let neutral = Oklch {
				l: 0.5,
				..flavor.colors.base.oklch
			};
			assert_eq!(
				pixels.as_slice()[40],
				rgba_pixel(neutral_outline(neutral, flavor.dark))
			);
			assert_eq!(pixels.as_slice()[40], pixels.as_slice()[41]);
		}
	}
}
