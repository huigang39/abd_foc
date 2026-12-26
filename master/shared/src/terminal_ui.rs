use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture, KeyCode},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};
use std::io::{self, IsTerminal, Stdout};

pub const ACCENT: Color = Color::Rgb(170, 220, 66);
pub const DIM: Color = Color::Rgb(140, 159, 184);
pub const PANEL: Color = Color::Rgb(24, 33, 47);
pub const TEXT: Color = Color::Rgb(223, 232, 244);

pub struct TerminalGuard;
impl TerminalGuard {
    pub fn check() -> Result<(), String> {
        if !io::stdout().is_terminal() {
            return Err(crate::terminal::tr(
                "This TUI requires an interactive terminal. Run it in a terminal or use --help.",
                "TUI 需要交互式终端, 请在终端中运行或用 --help 查看帮助",
            )
            .into());
        }
        Ok(())
    }
    pub fn enter() -> Result<(Self, Terminal<CrosstermBackend<Stdout>>), String> {
        Self::check()?;
        enable_raw_mode().map_err(|e| {
            crate::tr_format!("Cannot enable terminal input: {e}", "无法启用终端输入: {e}")
        })?;
        let guard = Self;
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)
            .map_err(|e| e.to_string())?;
        let terminal =
            Terminal::new(CrosstermBackend::new(io::stdout())).map_err(|e| e.to_string())?;
        Ok((guard, terminal))
    }
}
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        let _ = disable_raw_mode();
    }
}

#[derive(Default)]
pub struct Help {
    pub open: bool,
    offset: u16,
}

impl Help {
    pub fn handle(&mut self, key: KeyCode, editing: bool) -> bool {
        if key == KeyCode::F(1) || (!editing && key == KeyCode::Char('?')) {
            self.open = !self.open;
            self.offset = 0;
            return true;
        }
        if !self.open {
            return false;
        }
        match key {
            KeyCode::Esc | KeyCode::Char('q') => self.open = false,
            KeyCode::Down | KeyCode::Char('j') => self.offset = self.offset.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => self.offset = self.offset.saturating_sub(1),
            _ => {}
        }
        true
    }
    pub fn draw(&mut self, f: &mut Frame, name: &str, rows: &[(&str, &str)]) {
        if !self.open {
            return;
        }
        let area = f.area();
        let w = area.width.saturating_sub(2).min(72);
        let h = area.height.saturating_sub(2).min(rows.len() as u16 + 8);
        let window = Rect::new(
            area.x + (area.width - w) / 2,
            area.y + (area.height - h) / 2,
            w,
            h,
        );
        let mut lines = Vec::new();
        for (key, desc) in [
            (
                "Tab / Shift+Tab",
                crate::terminal::tr("Switch views", "切换视图"),
            ),
            (
                "↑ ↓ / k j",
                crate::terminal::tr("Select or scroll", "选择或滚动"),
            ),
        ]
        .iter()
        .chain(rows)
        .chain(
            [
                (
                    "F1 / ?",
                    crate::terminal::tr("Toggle help", "打开或关闭帮助"),
                ),
                (
                    "Esc",
                    crate::terminal::tr("Back / cancel", "返回 / 取消编辑"),
                ),
                ("q / Ctrl+C", crate::terminal::tr("Quit", "退出工具")),
            ]
            .iter(),
        ) {
            lines.push(Line::from(vec![
                Span::styled(format!("  {key:18} "), Style::default().fg(ACCENT)),
                Span::raw(*desc),
            ]));
        }
        self.offset = self
            .offset
            .min((lines.len() as u16).saturating_sub(h.saturating_sub(2)));
        f.render_widget(Clear, window);
        f.render_widget(
            Paragraph::new(lines)
                .style(Style::default().fg(TEXT).bg(PANEL))
                .block(
                    Block::default()
                        .title(format!(
                            " {name}  ·  {} ",
                            crate::terminal::tr("Shortcuts", "快捷键")
                        ))
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(DIM)),
                )
                .wrap(Wrap { trim: false })
                .scroll((self.offset, 0)),
            window,
        );
    }
}

pub fn footer(f: &mut Frame, area: Rect, tips: &str) {
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                crate::terminal::tr(" F1 Help ", " F1 帮助 "),
                Style::default()
                    .bg(ACCENT)
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                crate::terminal::tr(" q Quit  ·  Tab Switch  ·  ", " q 退出  ·  Tab 切换  ·  "),
                Style::default().fg(TEXT),
            ),
            Span::styled(tips, Style::default().fg(DIM)),
        ]))
        .style(Style::default().bg(PANEL)),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn help_only_consumes_shortcuts_outside_editing_and_fits_small_screens() {
        let mut help = Help::default();
        assert!(!help.handle(KeyCode::Char('?'), true));
        assert!(help.handle(KeyCode::F(1), false));
        for (w, h) in [(28, 6), (96, 30)] {
            let mut term = Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            term.draw(|f| help.draw(f, "test", &[("r", "刷新")]))
                .unwrap();
        }
        assert!(help.handle(KeyCode::Esc, false));
        assert!(!help.open);
    }
}
