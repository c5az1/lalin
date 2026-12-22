name: build
on: [push, workflow_dispatch]

permissions:
  contents: write   # dibutuhkan untuk membuat Release

jobs:
  windows:
    runs-on: windows-latest
    defaults:
      run:
        shell: bash
    steps:
      - uses: actions/checkout@v4
      - name: Baca versi dari src/main.rs
        run: |
          VERSION=$(sed -n 's/^[[:space:]]*const VERSION: &str = "\([^"]*\)".*/\1/p' src/main.rs | head -n 1 | tr -d '\r')
          if [ -z "$VERSION" ]; then
            echo "::error::Baris 'const VERSION: &str = \"x.y.z\";' tidak ditemukan di src/main.rs. Pastikan main.rs sudah versi terbaru."
            exit 1
          fi
          echo "VERSION=$VERSION" >> "$GITHUB_ENV"
          echo "Versi: $VERSION"
      - name: Unduh Npcap SDK
        shell: pwsh
        run: |
          Invoke-WebRequest https://npcap.com/dist/npcap-sdk-1.16.zip -OutFile sdk.zip
          Expand-Archive sdk.zip -DestinationPath npcap-sdk
          "LIB=$PWD\npcap-sdk\Lib\x64;$env:LIB" >> $env:GITHUB_ENV
      - name: Kompilasi
        run: cargo build --release
      - name: Beri nama berkas sesuai versi
        run: |
          mkdir dist
          cp target/release/netmon.exe "dist/lalin-v${VERSION}.exe"
      - name: Buat zip
        shell: pwsh
        run: Compress-Archive -Path "dist/lalin-v$env:VERSION.exe" -DestinationPath "lalin-v$env:VERSION-windows.zip"
      # GitHub otomatis mengompres artifact menjadi lalin-vX.Y.Z-windows.zip
      - uses: actions/upload-artifact@v4
        with:
          name: lalin-v${{ env.VERSION }}-windows
          path: dist/lalin-v${{ env.VERSION }}.exe
      # Kirim ke halaman Releases (hanya dari branch utama)
      - name: Kirim ke Release
        if: github.ref_name == github.event.repository.default_branch
        env:
          GH_TOKEN: ${{ github.token }}
          GH_REPO: ${{ github.repository }}
        run: |
          TAG="v${VERSION}"
          ZIP="lalin-v${VERSION}-windows.zip"
          if gh release view "$TAG" > /dev/null 2>&1; then
            gh release upload "$TAG" "$ZIP" --clobber
          else
            gh release create "$TAG" "$ZIP" --title "lalin $TAG" --generate-notes --target "$GITHUB_SHA"
          fi
