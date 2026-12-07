sudo password is the user password

We need to install gui libaries for slint

sudo apt update
sudo apt install libxkbcommon-x11-0 libxkbcommon0 libfontconfig1 libgl1-mesa-dri

(
other way - running in headless mode maybe makes more sense
sudo apt install libgbm-dev libdrm-dev libinput-dev libxkbcommon-dev
)

we also need to set 
export WAYLAND_DISPLAY=wayland-0 



we need to install one-wire protocol.

we find the values a:
 cat  /sys/bus/w1/devices/28-000000b3dd4d/temperature
