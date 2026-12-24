mod editor;
mod ui;

use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use editor::{Editor, TAB};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::env;
use std::io::{self, Stdout, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

fn setup_terminal() -> io::Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    if let Err(err) = execute!(
        stdout,
        EnterAlternateScreen,
        EnableBracketedPaste,
        EnableMouseCapture
    ) {
        let _ = disable_raw_mode();
        return Err(err);
    }

    // Đảm bảo nếu chương trình bị lỗi (panic) đột ngột thì terminal vẫn được khôi phục
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            DisableBracketedPaste,
            DisableMouseCapture
        );
        original_hook(panic_info);
    }));

    let backend = CrosstermBackend::new(stdout);
    match Terminal::new(backend) {
        Ok(terminal) => Ok(terminal),
        Err(err) => {
            let _ = disable_raw_mode();
            let _ = execute!(
                io::stdout(),
                LeaveAlternateScreen,
                DisableBracketedPaste,
                DisableMouseCapture
            );
            Err(err)
        }
    }
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableBracketedPaste,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}

fn compile_and_run(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    editor: &mut Editor,
) -> io::Result<()> {
    // 1. Lưu file trước khi biên dịch
    editor.save();
    let Some(path) = editor.file_path.clone() else {
        return Ok(());
    };

    let exe_path = path.with_extension(if cfg!(windows) { "exe" } else { "out" });

    // 2. Tạm tắt raw mode, màn hình phụ và chuột, rồi ép xuất hết bộ đệm
    restore_terminal(terminal)?;
    io::stdout().flush()?;

    println!("=== Compiling: {} ===", path.display());
    io::stdout().flush()?;

    // 3. Gọi g++ biên dịch
    let compile_status = Command::new("g++")
        .arg(&path)
        .arg("-o")
        .arg(&exe_path)
        .status();

    let mut need_pause = false; // Chỉ dừng khi có lỗi hoặc không chạy trên Windows

    match compile_status {
        Ok(status) if status.success() => {
            if cfg!(windows) {
                let cmd_str = format!("{} & echo. & pause & exit", exe_path.to_string_lossy());
                let _ = Command::new("cmd")
                    .args(["/C", "start", "C++ Output", "cmd", "/C", &cmd_str])
                    .spawn();
                editor.status_msg = "=== Compile successful, Run: ... ===".to_string();
            } else {
                println!("=== Compile successful, Run: ... ===\n");
                io::stdout().flush()?;
                let _ = Command::new(&exe_path).status();
                need_pause = true;
            }
        }
        Ok(_) => {
            println!("\n=== Compile error, please check your code. ===");
            need_pause = true;
        }
        Err(err) => {
            println!("\nCan't find g++: {}", err);
            need_pause = true;
        }
    }

    // 4. Chỉ dừng chờ Enter/Esc nếu có lỗi (hoặc khi chạy trực tiếp trên Linux/macOS)
    enable_raw_mode()?;
    if need_pause {
        println!("\n--- Press Enter to return to editor ---");
        io::stdout().flush()?;
        while event::poll(Duration::from_millis(50))? {
            let _ = event::read()?;
        }
        loop {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press
                    && matches!(key.code, KeyCode::Enter | KeyCode::Esc)
                {
                    break;
                }
            }
        }
    }

    // 5. Bật lại chế độ editor ngay lập tức
    execute!(
        terminal.backend_mut(),
        EnterAlternateScreen,
        EnableBracketedPaste,
        EnableMouseCapture
    )?;
    terminal.clear()?;
    Ok(())
}

fn run_app(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    editor: &mut Editor,
) -> io::Result<()> {
    loop {
        terminal.draw(|frame| ui::render(frame, editor))?;

        match event::read()? {
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                editor.follow_cursor = true;

                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let alt = key.modifiers.contains(KeyModifiers::ALT);
                let shift = key.modifiers.contains(KeyModifiers::SHIFT);

                match key.code {
                    KeyCode::Esc => break,
                    KeyCode::Char('s') | KeyCode::Char('S') if ctrl && !alt => editor.save(),
                    KeyCode::Char('a') | KeyCode::Char('A') if ctrl && !alt => editor.select_all(),
                    KeyCode::Char('c') | KeyCode::Char('C') if ctrl && !alt => {
                        editor.copy_selection()
                    }
                    KeyCode::Char('v') | KeyCode::Char('V') if ctrl && !alt => {
                        editor.paste_clipboard()
                    }
                    KeyCode::Enter => editor.insert_newline(),
                    KeyCode::Tab => editor.insert_text(TAB),
                    KeyCode::Backspace => editor.backspace(),
                    KeyCode::Delete => editor.delete_char(),
                    KeyCode::Left => editor.move_left(shift),
                    KeyCode::Right => editor.move_right(shift),
                    KeyCode::Up => editor.move_up(shift),
                    KeyCode::Down => editor.move_down(shift),
                    KeyCode::Home => editor.move_home(shift),
                    KeyCode::End => editor.move_end(shift),
                    KeyCode::PageUp => editor.move_page(-1, shift),
                    KeyCode::PageDown => editor.move_page(1, shift),
                    KeyCode::F(9) => compile_and_run(terminal, editor)?,
                    KeyCode::Char('/') if ctrl && !alt => editor.toggle_comment(),
                    KeyCode::Char(c) if !ctrl && !alt => editor.insert_char(c),
                    _ => {}
                }
            }

            Event::Paste(text) => {
                editor.insert_text(&text);
                editor.follow_cursor = true;
                editor.status_msg = "Đã paste".to_string();
            }

            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    editor.set_cursor_from_screen(mouse.column, mouse.row, false);
                }
                MouseEventKind::Drag(MouseButton::Left) => {
                    editor.set_cursor_from_screen(mouse.column, mouse.row, true);
                }
                MouseEventKind::ScrollUp => {
                    editor.scroll_row = editor.scroll_row.saturating_sub(3);
                    editor.follow_cursor = false;
                }
                MouseEventKind::ScrollDown => {
                    let max_scroll = editor.lines.len().saturating_sub(editor.last_view_height.max(1));
                    editor.scroll_row = (editor.scroll_row + 3).min(max_scroll);
                    editor.follow_cursor = false;
                }
                _ => {}
            },

            _ => {}
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().collect();
    let mut editor = if let Some(path_str) = args.get(1) {
        Editor::from_file(PathBuf::from(path_str))
    } else {
        Editor::new()
    };

    let mut terminal = setup_terminal()?;
    let res = run_app(&mut terminal, &mut editor);
    let restore_res = restore_terminal(&mut terminal);
    res.and(restore_res)
}