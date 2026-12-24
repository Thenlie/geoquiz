//! Interactive terminal UI: event loop, key handling and drawing.

use crate::data::{self, Country};
use crate::game::{Game, Outcome, TimerMode, format_time};
use crate::map::{self, HitMap, MapData, RenderOptions, Viewport};
use crate::mouse;
use crate::stats::{Record, Stats};
use crate::kitty;
use ratatui::DefaultTerminal;
use ratatui::Frame;
use ratatui::crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent,
};
use ratatui::crossterm::terminal::window_size;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::io::{self, stdout};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const GREEN: Color = Color::Rgb(98, 200, 130);
const RED: Color = Color::Rgb(226, 96, 88);
const DIM: Color = Color::Rgb(128, 136, 152);
const SLOT: Color = Color::Rgb(70, 76, 90);
const BLANK_SLOT: &str = "____________";

#[derive(PartialEq, Eq)]
enum View {
    Map,
    List,
}

pub struct App {
    countries: Vec<Country>,
    map: MapData,
    game: Game,
    stats: Stats,
    /// Which countries are asked (false = outside the region quiz, or
    /// Palestine in the 196 list).
    active: Vec<bool>,
    /// Region quiz name, or empty for the whole world.
    region: String,
    /// Camera region to jump to once the map size is known.
    pending_fit: Option<usize>,
    mode: TimerMode,
    view: View,
    viewport: Viewport,
    /// Screen area the map occupies, in cells.
    body: Rect,
    /// Size of one cell in pixels.
    cell: (usize, usize),
    map_dirty: bool,
    /// True if the terminal reports mouse positions in pixels, not cells.
    pixel_mouse: bool,
    /// Last mouse position reported (column, row; pixels if `pixel_mouse`).
    mouse: Option<(u16, u16)>,
    /// Which country is at each pixel of the map on screen.
    hits: Option<HitMap>,
    /// Country whose name is shown for the mouse position.
    hover: Option<usize>,
    confirm_give_up: bool,
    /// Best time before this game started.
    best: Option<Duration>,
    recorded: bool,
    /// Problem saving stats, shown instead of failing the game.
    save_error: Option<String>,
}

/// Fill colour of each country for the current game state.
pub fn country_colors(game: &Game) -> Vec<[u8; 3]> {
    (0..game.active.len())
        .map(|i| {
            if !game.active[i] {
                map::INACTIVE
            } else if game.found[i] {
                if game.last_found == Some(i) && !game.is_over() {
                    map::LAST_FOUND
                } else {
                    map::FOUND
                }
            } else if game.is_over() {
                map::MISSED
            } else {
                map::HIDDEN
            }
        })
        .collect()
}

impl App {
    /// `region` is an index into `data::REGIONS` for a region quiz.
    pub fn new(
        countries: Vec<Country>,
        active: Vec<bool>,
        mode: TimerMode,
        stats: Stats,
        region: Option<usize>,
    ) -> Self {
        let map = MapData::new(&countries);
        let game = Game::new(&countries, active.clone(), mode);
        let region = region.map_or("", |index| data::REGIONS[index]).to_string();
        let best = stats.best_time(&region, game.total);
        let pending_fit = map::region_index(&region);
        App {
            viewport: Viewport::world(&map),
            map,
            game,
            stats,
            active,
            region,
            pending_fit,
            mode,
            countries,
            view: View::Map,
            body: Rect::default(),
            cell: (10, 20),
            map_dirty: true,
            pixel_mouse: false,
            mouse: None,
            hits: None,
            hover: None,
            confirm_give_up: false,
            best,
            recorded: false,
            save_error: None,
        }
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        self.update_cell_size();
        self.pixel_mouse = mouse::enable(&mut stdout())?;
        loop {
            let mut body = Rect::default();
            terminal.draw(|frame| body = self.draw(frame))?;
            if body != self.body {
                self.body = body;
                self.map_dirty = true;
                let (w, h) = self.map_pixels();
                if w > 0 && h > 0 && let Some(index) = self.pending_fit.take() {
                    self.viewport = Viewport::fit(&self.map, &map::REGIONS[index], w, h);
                }
                self.viewport.clamp(&self.map, w, h);
            }
            if self.map_dirty && self.view == View::Map {
                self.draw_map()?;
                self.map_dirty = false;
            }

            // Wait for input, then drain everything queued so held keys do
            // not trigger one map render each.
            if event::poll(Duration::from_millis(100))? {
                loop {
                    if self.on_event(event::read()?) {
                        return Ok(());
                    }
                    if !event::poll(Duration::ZERO)? {
                        break;
                    }
                }
            }
            if self.game.tick() {
                self.map_dirty = true;
            }
            if self.game.is_over() && !self.recorded {
                self.record();
            }
        }
    }

    fn update_cell_size(&mut self) {
        if let Ok(size) = window_size()
            && size.width > 0
            && size.height > 0
            && size.columns > 0
            && size.rows > 0
        {
            self.cell = (
                (size.width / size.columns) as usize,
                (size.height / size.rows) as usize,
            );
        }
    }

    fn map_pixels(&self) -> (usize, usize) {
        (
            self.body.width as usize * self.cell.0,
            self.body.height as usize * self.cell.1,
        )
    }

    fn draw_map(&mut self) -> io::Result<()> {
        let Some(rgb) = self.render_map() else {
            return Ok(());
        };
        let (w, h) = self.map_pixels();
        kitty::draw(
            &mut stdout(),
            &rgb,
            w,
            h,
            self.body.x,
            self.body.y,
            self.body.width,
            self.body.height,
        )
    }

    /// Render the map image and refresh the mouse hit map. Returns None if
    /// there is no room for a map.
    fn render_map(&mut self) -> Option<Vec<u8>> {
        let (w, h) = self.map_pixels();
        if w == 0 || h == 0 {
            self.hits = None;
            self.hover = None;
            return None;
        }
        let options = RenderOptions {
            thick_borders: self.cell.1 >= 30,
            marker_radius: (self.cell.1 as f32 * 0.26).max(3.0),
        };
        let colors = country_colors(&self.game);
        let rendered = map::render(&self.map, &self.viewport, w, h, &colors, &options);
        self.hits = Some(rendered.hits);
        // The map moved or changed under a mouse that may be standing still.
        self.update_hover();
        Some(rendered.rgb)
    }

    /// Handle one terminal event. Returns true to quit.
    fn on_event(&mut self, event: Event) -> bool {
        match event {
            Event::Key(key) if key.kind == KeyEventKind::Press => self.on_key(key),
            Event::Mouse(MouseEvent { column, row, .. }) => {
                self.mouse = Some((column, row));
                self.update_hover();
                false
            }
            Event::Resize(..) => {
                self.update_cell_size();
                self.map_dirty = true;
                false
            }
            _ => false,
        }
    }

    fn on_key(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('c') {
            return true;
        }
        let confirming = std::mem::take(&mut self.confirm_give_up);
        let (w, h) = self.map_pixels();
        match key.code {
            KeyCode::Tab => {
                if self.view == View::Map {
                    self.view = View::List;
                    self.hover = None;
                    let _ = kitty::clear(&mut stdout());
                } else {
                    self.view = View::Map;
                    self.map_dirty = true;
                }
            }
            KeyCode::Left => self.pan(-0.2, 0.0),
            KeyCode::Right => self.pan(0.2, 0.0),
            KeyCode::Up => self.pan(0.0, -0.2),
            KeyCode::Down => self.pan(0.0, 0.2),
            KeyCode::Char('+' | '=') => {
                self.viewport.zoom_by(1.5, &self.map, w, h);
                self.map_dirty = true;
            }
            KeyCode::Char('-' | '_') => {
                self.viewport.zoom_by(1.0 / 1.5, &self.map, w, h);
                self.map_dirty = true;
            }
            // Region shortcuts are off in a region quiz; digits do nothing there.
            KeyCode::Char('0'..='9') if !self.region.is_empty() => {}
            KeyCode::Char(digit @ '0'..='9') => {
                // 1-9 pick a region; 0 is the world, same as 1.
                let index = (digit as usize - '0' as usize).saturating_sub(1);
                let region = &map::REGIONS[index];
                self.viewport = Viewport::fit(&self.map, region, w, h);
                self.game.message = region.name.to_string();
                self.map_dirty = true;
            }
            KeyCode::Esc if !self.game.is_over() => {
                if confirming {
                    self.game.give_up();
                    self.map_dirty = true;
                } else {
                    self.confirm_give_up = true;
                }
            }
            _ if self.game.is_over() => match key.code {
                KeyCode::Char('q') => return true,
                KeyCode::Char('n') => self.new_game(),
                _ => {}
            },
            KeyCode::Char('u' | 'w') if ctrl => self.game.clear_input(),
            KeyCode::Char(ch) if !ctrl => {
                if self.game.push_char(ch, &self.countries).is_some() {
                    self.map_dirty = true;
                }
            }
            KeyCode::Backspace => self.game.backspace(),
            KeyCode::Enter => {
                if self.game.submit(&self.countries).is_some() {
                    self.map_dirty = true;
                }
            }
            _ => {}
        }
        false
    }

    /// Work out which country name, if any, to show for the mouse position:
    /// guessed countries always, missed ones once the game is over, and
    /// never a country that is still to be guessed.
    fn update_hover(&mut self) {
        self.hover = None;
        if self.view != View::Map {
            return;
        }
        let (Some((column, row)), Some(hits)) = (self.mouse, &self.hits) else {
            return;
        };
        let (cell_w, cell_h) = self.cell;
        let (column, row) = (column as usize, row as usize);
        let (left, top) = (self.body.x as usize, self.body.y as usize);
        // Position in map pixels. Cell reports point at the cell's centre.
        let (x, y) = if self.pixel_mouse {
            (column.checked_sub(left * cell_w), row.checked_sub(top * cell_h))
        } else {
            (
                column.checked_sub(left).map(|c| c * cell_w + cell_w / 2),
                row.checked_sub(top).map(|r| r * cell_h + cell_h / 2),
            )
        };
        let (Some(x), Some(y)) = (x, y) else {
            return;
        };
        self.hover = hits.country_at(x, y).filter(|&i| {
            self.game.active[i] && (self.game.found[i] || self.game.is_over())
        });
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        let (w, h) = self.map_pixels();
        self.viewport.pan(dx, dy, &self.map, w, h);
        self.map_dirty = true;
    }

    fn new_game(&mut self) {
        self.game = Game::new(&self.countries, self.active.clone(), self.mode);
        self.best = self.stats.best_time(&self.region, self.game.total);
        self.recorded = false;
        self.map_dirty = true;
    }

    /// Save the finished game to the stats file.
    fn record(&mut self) {
        self.recorded = true;
        if self.game.found_count == 0 {
            return;
        }
        let Some(outcome) = self.game.outcome() else {
            return;
        };
        let (mode, limit_secs) = match self.mode {
            TimerMode::CountUp => ("countup", 0),
            TimerMode::Countdown(limit) => ("countdown", limit.as_secs()),
        };
        let missed = (0..self.countries.len())
            .filter(|&i| self.game.active[i] && !self.game.found[i])
            .map(|i| self.countries[i].code.clone())
            .collect();
        self.stats.games.push(Record {
            region: self.region.clone(),
            ended_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            mode: mode.to_string(),
            limit_secs,
            outcome: match outcome {
                Outcome::Won => "won",
                Outcome::GaveUp => "gave-up",
                Outcome::TimeUp => "time-up",
            }
            .to_string(),
            found: self.game.found_count,
            total: self.game.total,
            secs: self.game.elapsed().as_secs(),
            missed,
        });
        self.save_error = self.stats.save().err();
    }

    /// Draw the text UI. Returns the area reserved for the map.
    fn draw(&self, frame: &mut Frame) -> Rect {
        let [header, body, input, help, legend] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
            // Region key legend; not shown in a region quiz.
            Constraint::Length(if self.region.is_empty() { 1 } else { 0 }),
        ])
        .areas(frame.area());

        frame.render_widget(Paragraph::new(self.header_line()), header);
        if self.view == View::List {
            self.draw_list(frame, body);
        }

        let dim = Style::new().fg(DIM);
        if self.game.is_over() {
            let text = match &self.save_error {
                Some(error) => format!(" Stats not saved: {error}"),
                None => " n new game · q quit".to_string(),
            };
            frame.render_widget(Paragraph::new(text), input);
        } else {
            let message = if self.confirm_give_up {
                Span::styled(
                    "Esc again to give up, any other key to keep playing",
                    Style::new().fg(RED),
                )
            } else {
                Span::styled(self.game.message.as_str(), dim)
            };
            let line = Line::from(vec![
                Span::styled(" > ", Style::new().fg(GREEN)),
                Span::raw(self.game.input.as_str()),
                Span::raw("   "),
                message,
            ]);
            frame.render_widget(Paragraph::new(line), input);
            let cursor_x = input.x + 3 + self.game.input.chars().count() as u16;
            frame.set_cursor_position((cursor_x.min(input.right().saturating_sub(1)), input.y));
        }

        let keys = if self.view == View::Map {
            " Tab list · arrows pan · +/- zoom · Esc give up · Ctrl-C quit"
        } else {
            " Tab map · Esc give up · Ctrl-C quit"
        };
        frame.render_widget(Paragraph::new(Span::styled(keys, dim)), help);
        if self.view == View::Map && self.region.is_empty() {
            let regions: Vec<String> = map::REGIONS
                .iter()
                .enumerate()
                .map(|(i, region)| format!("{} - {}", i + 1, region.name))
                .collect();
            let text = format!(" {}", regions.join(" · "));
            frame.render_widget(Paragraph::new(Span::styled(text, dim)), legend);
        }
        body
    }

    fn header_line(&self) -> Line<'_> {
        let game = &self.game;
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let mut spans = vec![
            Span::styled(" geoquiz ", bold),
            Span::raw(self.region.as_str()),
            Span::styled(format!("  {}/{}", game.found_count, game.total), bold.fg(GREEN)),
        ];
        let time = match game.remaining() {
            Some(left) if !game.is_over() => format!("   {} left", format_time(left)),
            _ => format!("   {}", format_time(game.elapsed())),
        };
        spans.push(Span::raw(time));
        match game.outcome() {
            Some(Outcome::Won) => {
                let record = self.best.is_none_or(|best| game.elapsed() < best);
                let text = if record { "   Complete! New best time" } else { "   Complete!" };
                spans.push(Span::styled(text, bold.fg(GREEN)));
            }
            Some(Outcome::GaveUp) => spans.push(Span::styled("   Gave up", bold.fg(RED))),
            Some(Outcome::TimeUp) => spans.push(Span::styled("   Time up", bold.fg(RED))),
            None => {}
        }
        if let Some(best) = self.best {
            spans.push(Span::styled(
                format!("   best {}", format_time(best)),
                Style::new().fg(DIM),
            ));
        }
        if let Some(index) = self.hover {
            let color = if game.found[index] { GREEN } else { RED };
            spans.push(Span::styled(
                format!("   ● {}", self.countries[index].name),
                bold.fg(color),
            ));
        }
        Line::from(spans)
    }

    /// Countries grouped by region, alphabetical within each region. Unguessed
    /// countries are blank slots until the game ends, then shown in red.
    fn draw_list(&self, frame: &mut Frame, area: Rect) {
        let game = &self.game;
        let mut lines: Vec<Line> = Vec::new();
        for (region_index, region) in data::REGIONS.iter().enumerate() {
            let mut members: Vec<usize> = (0..self.countries.len())
                .filter(|&i| game.active[i] && self.countries[i].region == region_index)
                .collect();
            members.sort_by(|&a, &b| self.countries[a].name.cmp(&self.countries[b].name));
            if members.is_empty() {
                continue; // Region is not part of this quiz.
            }
            let found = members.iter().filter(|&&i| game.found[i]).count();
            lines.push(Line::styled(
                format!("{region} {found}/{}", members.len()),
                Style::new().add_modifier(Modifier::BOLD),
            ));
            for i in members {
                let name = self.countries[i].name.as_str();
                if game.found[i] {
                    lines.push(Line::styled(name, Style::new().fg(GREEN)));
                } else if game.is_over() {
                    lines.push(Line::styled(name, Style::new().fg(RED)));
                } else {
                    // Same length for every slot, so it gives no hint.
                    lines.push(Line::styled(BLANK_SLOT, Style::new().fg(SLOT)));
                }
            }
            lines.push(Line::raw(""));
        }

        // Flow the lines into as many columns as needed to fit the height.
        let height = area.height.max(1) as usize;
        let columns = lines.len().div_ceil(height).max(1);
        let column_width = (area.width as usize / columns).clamp(12, 36) as u16;
        for (column, chunk) in lines.chunks(height).enumerate() {
            let x = area.x + 1 + column as u16 * column_width;
            if x + 2 >= area.right() {
                break;
            }
            let width = (column_width - 1).min(area.right() - x);
            let rect = Rect::new(x, area.y, width, chunk.len() as u16);
            frame.render_widget(Paragraph::new(chunk.to_vec()), rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// App with a 180x46-cell map (10x20 px cells) below a one-row header.
    fn app(region: Option<usize>) -> App {
        let countries = data::load();
        let active = vec![true; countries.len()];
        let mut app = App::new(countries, active, TimerMode::CountUp, Stats::default(), region);
        app.body = Rect::new(0, 1, 180, 46);
        app.cell = (10, 20);
        app.render_map();
        app
    }

    fn hover_name(app: &mut App, column: u16, row: u16) -> Option<String> {
        app.mouse = Some((column, row));
        app.update_hover();
        app.hover.map(|i| app.countries[i].name.clone())
    }

    fn type_text(app: &mut App, text: &str) {
        for ch in text.chars() {
            app.game.push_char(ch, &app.countries);
        }
        app.render_map();
    }

    // Cells in the whole-world view: Paris, Madrid, mid-Atlantic.
    const FRANCE: (u16, u16) = (91, 17);
    const SPAIN: (u16, u16) = (88, 19);
    const OCEAN: (u16, u16) = (60, 19);

    #[test]
    fn hover_shows_only_guessed_countries_during_play() {
        let mut app = app(None);
        assert_eq!(hover_name(&mut app, FRANCE.0, FRANCE.1), None);
        type_text(&mut app, "france");
        assert_eq!(hover_name(&mut app, FRANCE.0, FRANCE.1).as_deref(), Some("France"));
        assert_eq!(hover_name(&mut app, SPAIN.0, SPAIN.1), None);
        assert_eq!(hover_name(&mut app, OCEAN.0, OCEAN.1), None);
    }

    #[test]
    fn hover_updates_when_country_is_guessed_under_still_mouse() {
        let mut app = app(None);
        app.mouse = Some(FRANCE);
        type_text(&mut app, "france");
        assert_eq!(app.hover.map(|i| app.countries[i].code.as_str()), Some("FRA"));
    }

    #[test]
    fn hover_shows_missed_countries_after_game_over() {
        let mut app = app(None);
        type_text(&mut app, "france");
        app.game.give_up();
        app.render_map();
        assert_eq!(hover_name(&mut app, SPAIN.0, SPAIN.1).as_deref(), Some("Spain"));
        assert_eq!(hover_name(&mut app, FRANCE.0, FRANCE.1).as_deref(), Some("France"));
        assert_eq!(hover_name(&mut app, OCEAN.0, OCEAN.1), None);
    }

    #[test]
    fn hover_uses_pixel_positions_when_available() {
        let mut app = app(None);
        app.pixel_mouse = true;
        type_text(&mut app, "france");
        // Same spots as the cell tests, in pixels (cell centre).
        assert_eq!(hover_name(&mut app, 915, 350).as_deref(), Some("France"));
        assert_eq!(hover_name(&mut app, 885, 390), None);
        // Header row is above the map.
        assert_eq!(hover_name(&mut app, 915, 5), None);
    }

    #[test]
    fn hover_ignores_countries_outside_region_quiz() {
        let europe = data::REGIONS.iter().position(|r| *r == "Europe");
        let countries = data::load();
        let active = countries.iter().map(|c| Some(c.region) == europe).collect();
        let mut app = App::new(countries, active, TimerMode::CountUp, Stats::default(), europe);
        app.body = Rect::new(0, 1, 180, 46);
        app.cell = (10, 20);
        app.viewport = Viewport::world(&app.map);
        app.game.give_up();
        app.render_map();
        assert_eq!(hover_name(&mut app, SPAIN.0, SPAIN.1).as_deref(), Some("Spain"));
        // Brazil is drawn but is not part of a Europe quiz.
        assert_eq!(hover_name(&mut app, 65, 30), None);
    }

    #[test]
    fn hover_is_off_in_list_view() {
        let mut app = app(None);
        type_text(&mut app, "france");
        app.view = View::List;
        assert_eq!(hover_name(&mut app, FRANCE.0, FRANCE.1), None);
    }
}
