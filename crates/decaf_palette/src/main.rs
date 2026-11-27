use std::io;

fn main() -> io::Result<()> {
	decaf_palette::write_palette(io::stdout().lock())
}
