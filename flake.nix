{
  description = "Owwrs: navegador ligero, nativo y sin telemetría";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            rustfmt
            clippy
            pkg-config
            gtk4
            libadwaita
            webkitgtk_6_0
            glib-networking
            cacert
            sqlite
            gsettings-desktop-schemas
            adwaita-icon-theme
            shared-mime-info
          ];

          shellHook = ''
            export GSETTINGS_SCHEMA_DIR="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}"
            export XDG_DATA_DIRS="${pkgs.adwaita-icon-theme}/share:${pkgs.shared-mime-info}/share:''${XDG_DATA_DIRS:-/usr/share}"
            export GIO_EXTRA_MODULES="${pkgs.glib-networking}/lib/gio/modules''${GIO_EXTRA_MODULES:+:$GIO_EXTRA_MODULES}"
            export SSL_CERT_FILE="${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
            export NIX_SSL_CERT_FILE="$SSL_CERT_FILE"
            export WEBKIT_DISABLE_DMABUF_RENDERER=''${WEBKIT_DISABLE_DMABUF_RENDERER:-0}
            echo "Entorno Owwrs listo. Ejecuta: cargo run"
          '';
        };
      });
    };
}
