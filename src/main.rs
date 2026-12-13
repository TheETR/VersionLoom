// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

fn main() {
    std::process::exit(versionloom::cli::main(std::env::args().skip(1).collect()));
}
