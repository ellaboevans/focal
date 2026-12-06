# dmgbuild settings for Focal.dmg, used by scripts/release.sh:
#   dmgbuild -s assets/dmg/dmg-settings.py -D app=build/Focal.app -D assets=assets "Focal" dist/Focal.dmg
# The window shows Focal and Applications side by side on background.png
# (background@2x.png on Retina screens), with no toolbar, sidebar or status bar.
# Icon positions match the tiles drawn in background.html.
import os.path

app = defines["app"]
assets = defines["assets"]

format = "ULFO"  # LZFSE compression: smaller than zlib, opens on macOS 10.11 and later
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(assets, "AppIcon.icns")  # the mounted disk's icon in Finder
background = os.path.join(assets, "dmg", "background.png")

window_rect = ((200, 160), (640, 400))
default_view = "icon-view"
show_toolbar = False
show_status_bar = False
show_pathbar = False
show_sidebar = False
show_tab_view = False
icon_size = 128
text_size = 13
icon_locations = {
    os.path.basename(app): (160, 190),
    "Applications": (480, 190),
}
