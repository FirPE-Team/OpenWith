use crate::icon::extract_icon_rgba;
use crate::launch::launch;
use crate::registry::{get_apps_for_extension, set_default_app, AppInfo};
use iced::border::Radius;
use iced::widget::{button, column, container, image, row, scrollable, text, Column};
use iced::{
    alignment, border, color, event, keyboard, window, Border, Color, Element, Font, Length,
    Padding, Shadow, Subscription, Task,
};

fn default_icon_handle() -> image::Handle {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for i in 0..size * size {
        rgba[i * 4] = 120;
        rgba[i * 4 + 1] = 120;
        rgba[i * 4 + 2] = 120;
        rgba[i * 4 + 3] = 200;
    }
    image::Handle::from_rgba(size as u32, size as u32, rgba)
}

#[derive(Debug, Clone)]
pub enum Message {
    AppSelected(usize),
    AlwaysOpen,
    OpenOnce,
    BrowseForApp,
    AppsLoaded(Vec<(AppInfo, Option<Vec<u8>>)>),
    BrowsedAppLoaded(Option<(AppInfo, Option<Vec<u8>>)>),
    Exit,
}

pub struct OpenWithApp {
    pub file_path: String,
    pub extension: String,
    apps: Vec<AppInfo>,
    icons: Vec<image::Handle>,
    selected: Option<usize>,
    error: Option<String>,
    loading: bool,
    /// 正在显示文件选择对话框时为 true，此时忽略失焦退出
    browsing: bool,
}

impl OpenWithApp {
    pub fn new(file_path: String, extension: String) -> (Self, Task<Message>) {
        let ext = extension.clone();
        let state = Self {
            file_path,
            extension,
            apps: Vec::new(),
            icons: Vec::new(),
            selected: None,
            error: None,
            loading: true,
            browsing: false,
        };

        let task = Task::perform(async move { load_apps(ext) }, Message::AppsLoaded);

        (state, task)
    }

    pub fn title(&self) -> String {
        format!("选择一个应用以打开此 .{} 文件", self.extension)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AppsLoaded(items) => {
                self.loading = false;
                let default_icon = default_icon_handle();
                for (app, icon_bytes) in items {
                    let handle = icon_bytes
                        .map(|b| image::Handle::from_rgba(32, 32, b))
                        .unwrap_or_else(|| default_icon.clone());
                    self.icons.push(handle);
                    self.apps.push(app);
                }
                if self.apps.is_empty() {
                    self.error =
                        Some("未找到关联应用，请点击\"在电脑上选择应用\"手动选择。".to_owned());
                }
                Task::none()
            }

            Message::AppSelected(index) => {
                self.selected = Some(index);
                Task::none()
            }

            Message::AlwaysOpen => {
                if let Some(idx) = self.selected {
                    let app = &self.apps[idx];
                    if let Err(e) = set_default_app(&self.extension, app) {
                        self.error = Some(format!("设置默认程序失败：{}", e));
                        return Task::none();
                    }
                    if let Err(e) = launch(&app.command, &self.file_path) {
                        self.error = Some(format!("启动程序失败：{}", e));
                        return Task::none();
                    }
                    std::process::exit(0);
                }
                Task::none()
            }

            Message::OpenOnce => {
                if let Some(idx) = self.selected {
                    let app = &self.apps[idx];
                    if let Err(e) = launch(&app.command, &self.file_path) {
                        self.error = Some(format!("启动程序失败：{}", e));
                        return Task::none();
                    }
                    std::process::exit(0);
                }
                Task::none()
            }

            Message::BrowseForApp => {
                self.browsing = true;
                Task::perform(async move { browse_for_app() }, Message::BrowsedAppLoaded)
            }

            Message::BrowsedAppLoaded(result) => {
                self.browsing = false;
                if let Some((app, icon_bytes)) = result {
                    let default_icon = default_icon_handle();
                    let handle = icon_bytes
                        .map(|b| image::Handle::from_rgba(32, 32, b))
                        .unwrap_or_else(|| default_icon.clone());
                    self.icons.push(handle);
                    self.apps.push(app);
                    self.selected = Some(self.apps.len() - 1);
                    self.error = None;
                }
                Task::none()
            }

            Message::Exit => {
                if !self.browsing {
                    std::process::exit(0);
                }
                Task::none()
            }
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        event::listen_with(|ev, _status, _id| match ev {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => Some(Message::Exit),
            iced::Event::Window(window::Event::Unfocused) => Some(Message::Exit),
            _ => None,
        })
    }

    pub fn view(&self) -> Element<'_, Message> {
        let title = text(self.title()).size(18).font(Font::DEFAULT);

        // 应用列表
        let app_list: Column<Message> = if self.loading {
            column![text("正在加载...").size(14)]
        } else if self.apps.is_empty() {
            column![text(self.error.as_deref().unwrap_or("未找到关联应用")).size(14)]
        } else {
            let mut col = column![].spacing(2);
            for (i, (app, icon)) in self.apps.iter().zip(self.icons.iter()).enumerate() {
                let is_selected = self.selected == Some(i);
                let icon_widget = image(icon.clone()).width(32).height(32);
                let label = text(&app.name).size(14);

                let row_content = row![icon_widget, label]
                    .spacing(10)
                    .align_y(alignment::Vertical::Center)
                    .padding(Padding::from([6, 12]));

                let item = button(row_content)
                    .on_press(Message::AppSelected(i))
                    .style(move |_theme, status| {
                        let bg = if is_selected {
                            Color::from_rgba(0.0, 0.47, 0.84, 0.15)
                        } else if matches!(status, iced::widget::button::Status::Hovered) {
                            Color::from_rgba(0.0, 0.0, 0.0, 0.05)
                        } else {
                            Color::TRANSPARENT
                        };
                        iced::widget::button::Style {
                            background: Some(iced::Background::Color(bg)),
                            border: Border {
                                color: if is_selected {
                                    Color::from_rgba(0.0, 0.47, 0.84, 0.5)
                                } else {
                                    Color::TRANSPARENT
                                },
                                width: 1.0,
                                radius: 4.0.into(),
                            },
                            text_color: Color::BLACK,
                            shadow: Shadow::default(),
                            snap: false,
                        }
                    })
                    .width(Length::Fill);

                col = col.push(item);
            }
            col
        };

        let scrollable_list =
            scrollable(container(app_list).width(Length::Fill).padding(4)).height(Length::Fill);

        // "在电脑上选择应用" 蓝色链接按钮
        let browse_btn = button(text("在电脑上选择应用").size(13).color(color!(0x0078D4)))
            .on_press(Message::BrowseForApp)
            .style(|_theme, _status| iced::widget::button::Style {
                background: Some(iced::Background::Color(Color::TRANSPARENT)),
                border: Border::default(),
                text_color: color!(0x0078D4),
                shadow: Shadow::default(),
                snap: false,
            })
            .padding(Padding::from([4, 0]));

        // 错误提示（仅在启动/设置出错时显示，不在列表空时重复显示）
        let error_row: Option<Element<Message>> = self
            .error
            .as_ref()
            .filter(|_| !self.apps.is_empty())
            .map(|e| {
                text(e)
                    .size(12)
                    .color(Color::from_rgb(0.8, 0.1, 0.1))
                    .into()
            });

        // 底部按钮
        let has_selection = self.selected.is_some();

        let always_btn = button(
            text("始终")
                .size(14)
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
        )
        .on_press_maybe(if has_selection {
            Some(Message::AlwaysOpen)
        } else {
            None
        })
        .style(move |_theme, status| primary_btn_style(has_selection, status))
        .width(Length::Fixed(200.0))
        .padding(Padding::from([9u16, 0]));

        let once_btn = button(
            text("仅一次")
                .size(14)
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
        )
        .on_press_maybe(if has_selection {
            Some(Message::OpenOnce)
        } else {
            None
        })
        .style(move |_theme, status| primary_btn_style(has_selection, status))
        .width(Length::Fixed(200.0))
        .padding(Padding::from([9u16, 0]));

        let btn_row = row![always_btn, once_btn]
            .spacing(12)
            .align_y(alignment::Vertical::Center);

        let mut content = column![title]
            .spacing(12)
            .padding(Padding {
                top: 16.0,
                right: 16.0,
                bottom: 12.0,
                left: 16.0,
            })
            .push(scrollable_list)
            .push(browse_btn);

        if let Some(err) = error_row {
            content = content.push(err);
        }

        content = content.push(
            container(btn_row)
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center)
                .padding(Padding::from([4u16, 0])),
        );

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(Color::WHITE)),
                border: border::Border {
                    color: Color::from_rgb8(0, 120, 215),
                    width: 1.0,
                    radius: Radius::new(0.0),
                },
                ..Default::default()
            })
            .into()
    }
}

fn primary_btn_style(
    enabled: bool,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let bg_color = if !enabled {
        Color::from_rgb(0.85, 0.85, 0.85)
    } else if matches!(status, iced::widget::button::Status::Hovered) {
        Color::from_rgb(0.0, 0.55, 0.95)
    } else if matches!(status, iced::widget::button::Status::Pressed) {
        Color::from_rgb(0.0, 0.35, 0.75)
    } else {
        Color::from_rgb(0.0, 0.47, 0.84)
    };

    iced::widget::button::Style {
        background: Some(iced::Background::Color(bg_color)),
        border: Border {
            radius: 4.0.into(),
            ..Default::default()
        },
        text_color: if enabled {
            Color::WHITE
        } else {
            Color::from_rgb(0.5, 0.5, 0.5)
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

fn load_apps(ext: String) -> Vec<(AppInfo, Option<Vec<u8>>)> {
    let apps = get_apps_for_extension(&ext);
    apps.into_iter()
        .map(|app| {
            let icon = extract_icon_rgba(&app.exe_path);
            (app, icon)
        })
        .collect()
}

fn browse_for_app() -> Option<(AppInfo, Option<Vec<u8>>)> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE,
    };

    let hwnd = unsafe { GetForegroundWindow() };
    let has_hwnd = !hwnd.is_invalid();
    if has_hwnd {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    let result = native_dialog::FileDialogBuilder::default()
        .set_title("选择应用程序")
        .add_filter("可执行文件", &["exe"])
        .open_single_file()
        .show()
        .ok()
        .flatten();

    if has_hwnd {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    let exe_path = result?;
    let exe_str = exe_path.to_string_lossy().to_string();
    let command = format!("\"{}\" \"%1\"", exe_str);
    let name = exe_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("未知程序")
        .to_owned();
    let icon = extract_icon_rgba(&exe_str);

    Some((
        AppInfo {
            name,
            exe_path: exe_str,
            command,
            prog_id: None,
        },
        icon,
    ))
}
