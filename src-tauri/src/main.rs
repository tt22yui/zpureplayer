// 发行版不弹出额外的控制台窗口，勿删。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    zpure_player_lib::run();
}
