use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
	let ui_dir = PathBuf::from(
		env::var_os("DEP_DECAF_UI_DIR").expect("decaf_ui must export the UI_DIR build metadata"),
	);

	let lucide = PathBuf::from(
		env::var_os("DEP_DECAF_LUCIDE_FILE")
			.expect("decaf_ui must export the LUCIDE_FILE build metadata"),
	);
	let editor_libraries =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/slint-libraries");
	if let Err(error) = fs::create_dir_all(&editor_libraries)
		.and_then(|()| fs::copy(&lucide, editor_libraries.join("lucide.slint")))
	{
		println!("cargo::warning=Could not copy Lucide for Slint editor previews: {error}");
	}
	let libraries = HashMap::from([
		("decaf".to_string(), ui_dir),
		("lucide".to_string(), lucide),
	]);

	slint_build::compile_with_config(
		"ui/app.slint",
		slint_build::CompilerConfiguration::new().with_library_paths(libraries),
	)
	.expect("Slint build failed");
}
