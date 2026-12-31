Lenswright - local AI workbench
===============================

Start the app:
  Windows  double-click lenswright.exe
  Linux    ./lenswright        (./install-desktop.sh adds it to the app menu)

lw-native is the same server without a window, for a computer without a screen:
  lw-native --port 8101        then open http://127.0.0.1:8101/webui

Engines and models are not included. The app downloads the ones you choose
(Models > Engines, Models > Catalogue) and checks every engine download.

Your settings, models and results are kept outside this folder:
  Windows  %APPDATA%\Lenswright
  macOS    ~/Library/Application Support/Lenswright
  Linux    ~/.local/share/Lenswright

Update: Settings > Updates. Replacing this folder by hand works as well.

Linux needs GTK 3, libayatana-appindicator3, libxdo and ALSA (Debian/Ubuntu:
  sudo apt install libgtk-3-0 libayatana-appindicator3-1 libxdo3 libasound2).

Help: https://github.com/DracieVajko/lenswright-pc
