{
  lib,
  rustPlatform,
  installShellFiles,
  src,
}:

rustPlatform.buildRustPackage {
  pname = "nova";
  version = "0.3.4";

  inherit src;

  cargoLock.lockFile = src + "/Cargo.lock";

  # Tooling binary is not part of the Nix package.
  cargoBuildFlags = [
    "--bin"
    "nova"
  ];
  cargoTestFlags = [
    "--lib"
  ];

  nativeBuildInputs = [ installShellFiles ];

  # Same files as `nova man` / `nova completions <shell>`.
  postInstall = ''
    installManPage assets/man/nova.1
    installShellCompletion --cmd nova \
      --bash assets/shell/nova.bash \
      --zsh assets/shell/_nova \
      --fish assets/shell/nova.fish
  '';

  meta = with lib; {
    description = "TUI launcher for terminal applications";
    homepage = "https://github.com/Teknoloji-Filozoflari/Nova";
    license = with licenses; [
      mit
      asl20
    ];
    mainProgram = "nova";
    # Primarily a Linux TUI; Darwin builds are best-effort.
    platforms = platforms.unix;
  };
}
