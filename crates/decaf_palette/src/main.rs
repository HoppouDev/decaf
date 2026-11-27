use std::ops::RangeInclusive;

pub const STEP: usize = 25;
pub const RANGE: RangeInclusive<u32> = 0..=1000;
pub const MIDPOINT: i32 = 500;

pub const LIGHTNESS_STEPS: [(u16, f32); 11] = [
	(50, 0.97),
	(100, 0.92),
	(200, 0.85),
	(300, 0.75),
	(400, 0.65),
	(500, 0.55),
	(600, 0.45),
	(700, 0.35),
	(800, 0.25),
	(900, 0.18),
	(950, 0.12),
];

fn main() {
	for i in RANGE.step_by(STEP) {
		print!("{} oklch(0.58, 0.1, 200)", i);
	}

	println!();
}
