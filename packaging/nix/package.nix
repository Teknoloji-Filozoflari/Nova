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

  # The Nix build sandbox has no home directory (HOME=/homeless-shelter), but
  # several tests create files under $HOME (store installs, PATH shims,
  # launcher working directories). Give them a throwaway one.
  preCheck = ''
    export HOME="$(mktemp -d)"
  '';
  # Some tests change HOME / XDG variables for the whole process; run them one
  # at a time so a package build is never failed by a race between tests.
  dontUseCargoParallelTests = true;
  # This test expects some CLI tools to be on PATH (it resizes the category
  # column of installed tools); the sandbox PATH holds none, so it cannot pass
  # here. It runs in CI.
  checkFlags = [
    "--skip=app::tests::focused_panel_resize_is_per_screen_without_bleed"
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
