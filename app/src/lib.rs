//! # Octant
//!
//! A desktop workbench for time-series data. This crate is the egui desktop
//! app: the workbench (rail, top bar, Sources, plots and the other views,
//! Selection, timeline, top bar and a welcome page) over recordings, files
//! and live connections. The data and time model lives in the `octant-origin`
//! crate, which the app builds on.
//! This file is the crate root: it declares the modules and the public API.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/lib.rs` | Entry | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`run`] | fn | starts logging and the crash report, opens the workbench and runs until it closes; takes the [`cli::RunOptions`] |
//! | [`cli`] | module | command-line parsing, used by the binary |
//! | [`app`], [`state`], [`theme`], [`ui`] | modules (crate-private) | the application, documented below |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`app::run`], [`logging::init`], [`crash::watch`] |
//! | Used by | `app/src/main.rs` (calls [`run`] and [`cli`]) |
//!
//! ## Module map
//!
//! Every module in the crate, in the order of the layers below. Each link opens
//! the module's page, whose header lists its interface and dependencies; the
//! `[src]` link on that page opens the source.
//!
//! - [`cli`]: parses the command line; the binary maps the outcome to an exit code
//! - [`app`]: the eframe application and its frame loop
//!   - [`app::window`]: opens the native window and picks what draws it
//!   - [`app::placement`]: where the window is, and one that opened off every screen brought back
//!   - [`app::reader`]: how often the window is described to a screen reader
//!   - [`app::remember`]: the settings of the last launch taken up, and what changed written
//!   - [`app::layout`]: the regions of one frame, in their order
//!   - [`app::keys`]: the shortcuts, the keys of a replay, the dropped files
//!   - [`app::testing`](app): what the tests reach beside the state
//! - [`app_icon`]: the window and taskbar icon, embedded from `app/assets/app-icon/`
//! - [`logging`]: `OCTANT_LOG`: structured logging to standard error, off unless asked for
//! - [`crash`]: what a panic says, kept in a file beside the settings
//! - [`frame_time`]: the mean of the last frames' interface time, for the top bar's readout
//! - [`requests`]: what a frame asks for: intents for the state, commands for the files and for the live connections
//! - [`files`]: carries out what is asked of files, and hands what the workers answer to the state
//!   - [`files::dialogs`](files): the system's Open and Save dialogs, and the folder each starts in
//!   - [`files::loads`](files): opens recordings, the sample and scenes: checked, named, loaded on workers
//!   - [`files::loads::tests`](files): files opened, refused and named
//!   - [`files::import`]: what a worker does to open a recording
//!   - [`files::import::tests`](files::import): the memory a load asks for, the sample, the name a file gives
//!   - [`files::workspaces`]: the workspace file: read on a worker, applied in one step, saved whole
//!   - [`files::workspaces::tests`](files::workspaces): what waits behind a workspace, what a refusal leaves
//!   - [`files::exports`](files): sources, plots and the terminal's lines written out
//!   - [`files::run_files`](files): the run files, written on workers
//!   - [`files::writes`](files): one write of a file at a time, the latest last
//!   - [`files::testing`](files): file commands run by a test, with paths it chooses
//! - [`differences`]: the differences of the comparisons, computed on workers
//! - [`export`]: writes a source's channels to a CSV file on a worker thread, with progress and cancel
//! - [`picture`]: a plot as an SVG or PNG file, made from the shapes it painted
//! - [`live`]: runs the live connections: the reader threads, their queues, Connect and Disconnect, what the frame hands to the state
//!   - [`live::tests`](live): what one poll hands over, how connections end
//!   - [`live::testing`](live): a runtime with a scripted reader, or the simulator, for the tests of the parts
//!   - [`live::request`](live): what a connection is asked for, and the reader's settings made from it
//!   - [`live::request::tests`](live): names, words and settings of each transport
//!   - [`live::link`](live): an open connection, and the reader behind it
//!   - [`live::tracker`](live): a link's state and rate, from what arrived
//!   - [`live::tracker::tests`](live): when a link is stale, and the rate it shows
//!   - [`live::recording`](live): the recordings, each following its source across reconnects
//!   - [`live::recording::tests`](live): one file, every sample, a clean end
//!   - [`live::terminal`](live): the open terminal's feed, with the main window or with its own
//!   - [`live::terminal::tests`](live): what a terminal asks of its connection
//!   - [`live::capture`](live): the terminal's capture to a file
//!   - [`live::capture::tests`](live): every line, wherever the terminal is
//!   - [`live::remember`](live): device files made from a connected source
//!   - [`live::folders`](live): where recordings, captures and device files go
//! - [`devices`]: device files: read and written as TOML with the line and column of an error, the folder `Documents/Octant/Devices`, and its listing on a worker thread
//!   - [`devices::read`]: the text of a device file into a checked device
//!     - [`devices::read::tests`](devices::read): what a file reads into, and what a wrong one is told
//!   - [`devices::write`](mod@devices::write): a device into a commented file that reads back as itself
//!     - [`devices::write::tests`](mod@devices::write): every valid device reads back as itself
//!   - [`devices::binary`]: the `[[message]]` tables of a device file: one binary message read and written
//!   - [`devices::detail`]: the `kind`, `states`, `limits` and `range` keys of a channel in a device file, read and written
//!   - [`devices::folder`]: the files of the devices folder, and which device a port is
//!     - [`devices::folder::tests`](devices::folder): what the folder lists, and which device a port is
//!   - [`devices::remember`](mod@devices::remember): a device file written from a connection
//!     - [`devices::remember::tests`](mod@devices::remember): what is written, and what is never overwritten
//!   - [`devices::testing`](devices): the board of the design and the entries the tests share
//! - [`recordings`]: where a live source's recording and a terminal capture go and what they are called (`Documents/Octant/Recordings`, `Documents/Octant/Captures`), and showing those folders
//! - [`terminal_window`]: what a popped-out terminal shares with its window: the model, the feed and the controls' wants, drained by the window's frame and the main window's logic, which window draws it, and the waker that keeps it drawn
//! - [`terminal_capture`]: writes every line a terminal receives to a file on a thread of its own, never blocking the interface
//! - [`numbers`]: counts, sizes and durations as text, shared by the state and the interface
//! - [`worker`]: one piece of work on a thread of its own, and where its answer arrives: what loads, saves and listings run on
//! - [`disk`]: how a file the user cares about is written: whole, or not at all
//! - [`parallel`]: one function over many items on the machine's cores, for work inside a frame
//! - [`paths`]: a resolved path read the way a person does (no extended-length prefix)
//! - [`run_file`]: the `.octrun` file beside a data file: what was added to a run after it was recorded, read, written and put over the run of an opened source
//! - [`workspace_file`]: a workspace as a versioned JSON document, and back
//!   - [`workspace_file::saved`]: the parts of the document that differ from what the app holds
//!   - [`workspace_file::acknowledged`]: the acknowledged alerts, as the file lists them
//!   - [`workspace_file::capture`]: the document of what is open
//!     - [`workspace_file::capture::tests`](workspace_file::capture): its paths, differences and offsets
//!   - [`workspace_file::read`]: the document of a text
//!   - [`workspace_file::check`]: what a file is refused for
//!   - [`workspace_file::tests`](workspace_file): the golden file, and what goes out and comes back the same
//!     - [`workspace_file::tests::layouts`](workspace_file): the panels and the pages of a file
//!     - [`workspace_file::tests::plots`](workspace_file): what a file says of a plot
//!     - [`workspace_file::tests::refusals`](workspace_file): the files that do not open
//! - [`drawing`]: how views ask a thread for pictures and take them, and the graphics device they share
//! - [`map_host`]: the thread that draws the Earth under every map that is open
//! - [`terrain`]: the real ground around the camera of a 3D view, from the elevation files in `Documents/Octant/Terrain`
//! - [`scene_host`]: the thread of each 3D view: reads its scene file and draws the latest picture asked for
//! - [`settings`]: what Octant remembers between launches: the theme, the live memory, the window, the dialogs' folders and the files opened last
//!   - [`settings::place`]: where `settings.toml` is on each system
//!   - [`settings::memory`]: the machine's memory and the most live sources may be given
//!   - [`settings::read`]: the text of the file checked: good, newer or damaged
//!   - [`settings::write`](mod@settings::write): the keys that changed, put into the file's own table
//!   - [`settings::store`]: the file of one window, read when it opens and written key by key
//!   - [`settings::store::tests`](settings::store): the file through a session, damaged, newer and shared by two windows
//! - [`fuzzing`](crate): with the `fuzzing` feature only, the device, run and workspace file readers as functions of bytes, for the fuzz targets
//! - [`state`]: the application state and its one reducer, free of egui
//!   - [`state::app_state`]: [`AppState`](state::AppState) and `apply` and the other functions the state's header lists, the only code that changes it
//!     - [`state::app_state::live_door`](state::app_state): `receive_live`, the live door, and its tests
//!       - [`state::app_state::live_door::tests`](state::app_state): the live door's tests
//!       - [`state::app_state::live_door::follow`](state::app_state): the window that follows the newest data, and what each gesture does to it
//!         - [`state::app_state::live_door::follow::tests`](state::app_state): the following's tests
//!       - [`state::app_state::live_door::layout`](state::app_state): a connection's channels, new, named late, or checked against the source it continues
//!         - [`state::app_state::live_door::layout::tests`](state::app_state): the layouts' tests
//!       - [`state::app_state::live_door::samples`](state::app_state): the first samples, which make the source, and the batches after them
//!         - [`state::app_state::live_door::samples::tests`](state::app_state): the samples' tests
//!       - [`state::app_state::live_door::memory`](state::app_state): the budget the live channels share, and the trim to it
//!         - [`state::app_state::live_door::memory::tests`](state::app_state): the memory's tests
//!     - [`state::app_state::replay`](state::app_state): the playhead of a replay, and its intents
//!     - [`state::app_state::reuse_door`](state::app_state): the layout of a workspace, used for the open data
//!       - [`state::app_state::reuse_door::tests`](state::app_state): its tests
//!     - [`state::app_state::source_door`](state::app_state): removing a source, or every disconnected one, and what that forgets
//!       - [`state::app_state::source_door::tests`](state::app_state): the source door's tests
//!     - [`state::app_state::mark`](state::app_state): what the Mark button and the `M` key do: which source, where and by which road
//!     - [`state::app_state::page_door`](state::app_state): the pages of views: turning them, moving a view between them, and which view is active
//!     - [`state::app_state::run_door`](state::app_state): a source's run: the intent that sets its details, the run files the state queues, and the notices of those that fail
//!       - [`state::app_state::run_door::tests`](state::app_state): the run door's tests
//!     - [`state::app_state::alerts_door`](state::app_state): reading what is new, against the limits and for silences, and the intents about an alert
//!       - [`state::app_state::alerts_door::tests`](state::app_state): the alerts door's tests
//!     - [`state::app_state::align_door`](state::app_state): moving a source in time: the intent that sets its offset, and what it refuses
//!       - [`state::app_state::align_door::tests`](state::app_state): the align door's tests
//!     - [`state::app_state::flights_door`](state::app_state): the intent that chooses the flights shown and compared
//!     - [`state::app_state::compare_door`](state::app_state): comparing two sources: the intents that choose them and compare them, the differences kept as channels of the derived source, and their recomputing
//!       - [`state::app_state::compare_door::tests`](state::app_state): the compare door's tests
//!     - [`state::app_state::load_door`](state::app_state): what loads deliver: files that start, open or fail, in the order they started
//!       - [`state::app_state::load_door::tests`](state::app_state): the load door's tests
//!     - [`state::app_state::workspace_door`](state::app_state): what an opened workspace replaces and restores
//!       - [`state::app_state::workspace_door::tests`](state::app_state): the workspace door's tests
//!     - [`state::app_state::placing`](state::app_state): the plots a new source's channels go to
//!       - [`state::app_state::placing::tests`](state::app_state): the placing's tests
//!     - [`state::app_state::views_door`](state::app_state): views added, moved and removed, and the channels in them
//!       - [`state::app_state::views_door::tests`](state::app_state): the views door's tests
//!     - [`state::app_state::window_door`](state::app_state): the time shown, a plot's own range, and the cursors
//!       - [`state::app_state::window_door::tests`](state::app_state): the time and cursors door's tests
//!     - [`state::app_state::look_door`](state::app_state): how a view or a channel looks: ranges, colors, highlights, legend, limits, cameras
//!       - [`state::app_state::look_door::tests`](state::app_state): the look door's tests
//!     - [`state::app_state::notices`](state::app_state): the messages for the user: kept, closed by themselves, forgotten
//!       - [`state::app_state::notices::tests`](state::app_state): the notices' tests
//!     - [`state::app_state::testing`](state::app_state): files opened as the loader opens them, for the doors' tests
//!       - [`state::app_state::testing::live`](state::app_state): connections as the live runtime opens them, for the doors' tests
//!     - [`state::app_state::terminal_door`](state::app_state): the terminal's door: opening, feeding, sends and their results
//!   - [`state::difference`]: a difference of two channels as the state keeps it: its definition, its status and the job a worker runs
//!   - [`state::alerts`]: when the channels were outside their limits and the sources silent, and which of those the user has seen
//!     - [`state::alerts::silences`](state::alerts): when a source, or some of its channels, sent nothing
//!   - [`state::align`]: the one place that adds a source's offset to a time or takes it away, and reads and writes an offset as text
//!   - [`state::intent`]: every state change a region can request, as data
//!   - [`state::color_scheme`]: whether the workbench is shown dark or light
//!   - [`state::welcome_picture`]: which picture lies behind the welcome page
//!   - [`state::limits`]: a channel's warning and alarm limits and range, the source's or the user's, and the one level check
//!     - [`state::limits::tests`](state::limits): the range rule, the checks and the text of the six fields
//!   - [`state::cursors`]: the two measurement cursors on the shared time axis
//!   - [`state::grouping`]: where the channels of a new file go: one plot per unit
//!   - [`state::layout`]: where the views sit: a tree of splits and tab groups
//!     - [`state::layout::tree`]: the panels of one page: tab groups, and splits that share their area
//!     - [`state::layout::tests`](state::layout): the invariants, for each change and for random sequences of them
//!   - [`state::display`]: how one numeric channel is shown: its trace color and line width
//!   - [`state::views`]: the views, which one is active, and what each shows
//!     - [`state::views::plot`]: the plot kind's state, its channels
//!     - [`state::views::readouts`]: the readouts kind's state, its channels
//!     - [`state::views::alerts`]: the alerts kind's state: which are listed
//!     - [`state::views::map`]: the map kind's state: the place shown, the look and the positions left out
//!     - [`state::views::scene`]: the 3D kind's state: its scene file and its camera
//!     - [`state::views::table`]: the table kind's state: its channels as columns
//!     - [`state::views::xy`]: the XY kind's state: an X channel, the Y channels, the style and the scales
//!     - [`state::views::terminal`]: the terminal kind's state: none, the terminal model has it all
//!   - [`state::run`]: a source as a run: what its recording holds and what its run file changes
//!   - [`state::source`]: one opened recording or live connection
//!   - [`state::state_levels`]: which states of a channel are a warning or an alarm
//!   - [`state::terminal`]: a live source's terminal: its raw lines, modes, pause, history, and the pure parts of sending
//!   - [`state::flights`]: the recordings and connections that are one flight, and the two flights compared
//!   - [`state::live`]: a live connection's events, the state's third door
//!   - [`state::loading`]: loads starting, finishing or refused, and notices
//!   - [`state::names`]: what a view calls its channels, with the source where two have one label
//!   - [`state::positions`]: the latitudes and longitudes in the data that belong together, for the map
//!   - [`state::recent`]: the files opened last, for the welcome page
//! - [`ui`]: everything drawn
//!   - [`ui::regions`]: the areas of the shell
//!     - [`ui::regions::top_bar`]: panel toggles and the theme toggle
//!     - [`ui::regions::source_explorer`]: the Sources panel: open recordings, live sources and their channels
//!       - [`ui::regions::source_explorer::add_menu`](mod@ui::regions::source_explorer::add_menu): the `+` button and its menu
//!       - [`ui::regions::source_explorer::channel_row`](mod@ui::regions::source_explorer::channel_row): the row of one channel: its swatch, name, value, small trace and unit
//!       - [`ui::regions::source_explorer::details`](mod@ui::regions::source_explorer::details): what a source's hover tells
//!       - [`ui::regions::source_explorer::header`](mod@ui::regions::source_explorer::header): the name row of a source, and of a connection still waiting for data
//!       - [`ui::regions::source_explorer::menu`](mod@ui::regions::source_explorer::menu): the menu a right-click on a source's name opens
//!       - [`ui::regions::source_explorer::events`]: the events list under a source: newest first, a click goes to the event, a right-click renames, notes or deletes it
//!       - [`ui::regions::source_explorer::link_block`]: how the link of one live source is doing, at the foot of the panel
//!       - [`ui::regions::source_explorer::transitions`]: the Mark transitions form of an on/off or state channel: one event for each change into a value
//!     - [`ui::regions::connect`]: the Connect form of a live source, in the middle of the window
//!       - [`ui::regions::connect::form`]: its values, and what they ask for
//!         - [`ui::regions::connect::form::tests`](ui::regions::connect::form): the defaults, the limits and what is wrong
//!       - [`ui::regions::connect::settings`]: the settings of the transport chosen
//!       - [`ui::regions::connect::lists`]: the serial ports and the device files
//!     - [`ui::regions::align_form`]: the form that aligns a source on an event of each of two sources or by a typed offset, over the Sources panel
//!     - [`ui::regions::find`]: finds a channel, a view or a command by name: the top bar's field and Ctrl K
//!     - [`ui::regions::pages`]: which page of views is shown, the arrows that turn the pages and the button that adds one
//!     - [`ui::regions::record`]: the button that records a live source
//!     - [`ui::regions::run_details`]: the form of a source's run details (operator and notes), over the Sources panel
//!     - [`ui::regions::settings_dialog`]: the Settings dialog the top bar opens: the theme, the welcome picture and the live memory budget
//!     - [`ui::regions::shortcuts_dialog`]: the list of what the keyboard does
//!     - [`ui::regions::window_frame`]: the window buttons at the top bar's right end, and the edges that resize the window
//!     - [`ui::regions::workspace`]: the central area
//!       - [`ui::regions::workspace::picture`]: the welcome page's picture, in dots on a grid
//!       - [`ui::regions::workspace::scenes`]: what each welcome picture shows: strands, a turn, engine fire
//!       - [`ui::regions::workspace::welcome`]: the welcome page, shown while nothing is open
//!       - [`ui::regions::workspace::notices`]: messages such as why a file did not open
//!     - [`ui::regions::inspector`]: the Selection panel: the active view's header and sections, and Measurement
//!     - [`ui::regions::timeline`]: the Timeline panel: the visible range, the cursors' difference and Show all
//!       - [`ui::regions::overview`]: the canvas in it: the whole extent, a lane for each source and the brush that is the visible range
//!         - [`ui::regions::overview::tests`](ui::regions::overview): the lane classes and the brush's ranges
//!     - [`ui::regions::status`]: in the top bar, the logo with the totals, running work, link state
//!     - [`ui::regions::drop_overlay`]: "Drop to open" while files hover over the window
//!   - [`ui::dock`]: the layout tree drawn: splits, dividers, tab groups
//!     - [`ui::dock::divider`]: a divider between two children, and dragging it
//!     - [`ui::dock::drag`]: moving a view by dragging its tab: drop zones, the preview, the drop
//!     - [`ui::dock::tabs`]: a panel's tab bar
//!   - [`ui::views`]: how each kind of view is drawn, inside its panel
//!     - [`ui::views::readouts`]: the readouts kind: one card per channel, as a number, a gauge or a bar
//!       - [`ui::views::readouts::card`]: what a card says, read from a channel
//!       - [`ui::views::readouts::chart`]: the channels as one bar chart in place of the cards
//!       - [`ui::views::readouts::headline`](mod@ui::views::readouts::headline): a value as a short number
//!       - [`ui::views::readouts::hold`]: the digits, held so that they can be read
//!       - [`ui::views::readouts::draw`]: the cards drawn on their sheet
//!       - [`ui::views::readouts::header`]: the title of a card, and its menu
//!       - [`ui::views::readouts::seen`](ui::views::readouts): what the cards were drawn like, for the tests
//!       - [`ui::views::readouts::tests`](ui::views::readouts): what a card says, short numbers, held digits
//!       - [`ui::views::readouts::figure`]: how large the values of a view are and where they go
//!       - [`ui::views::readouts::gauge`]: the arc and the bar, and their ticks
//!         - [`ui::views::readouts::gauge::tests`](ui::views::readouts): the arc's points and the fill
//!       - [`ui::views::readouts::sheet`]: the layout all cards of a view share
//!     - [`ui::views::limits_editor`]: the Limits section of the Selection panel: six fields, Apply and Reset
//!     - [`ui::views::moment`](ui::views): the moment the 3D view and the map show, and the values then
//!     - [`ui::views::alerts`]: the alerts kind: the list, going to one, and acknowledging
//!     - [`ui::views::track`]: where a vehicle has been, drawn from few points at any scale
//!     - [`ui::views::tracks`]: the positions read into tracks a few milliseconds a frame, for the map and the 3D view
//!     - [`ui::views::map`]: the map kind: the Earth, the tracks and the vehicles on it
//!       - [`ui::views::map::alerts`]: where on its way a vehicle was when a channel of its was outside its limits
//!       - [`ui::views::map::frame`]: where a latitude and a longitude are on the screen
//!       - [`ui::views::map::eye`]: what the map shows from one frame to the next, and the way there
//!       - [`ui::views::map::ground`]: the Earth's picture, laid where it belongs
//!       - [`ui::views::map::trail`]: a track's lines before and after the moment, and the one near the pointer
//!       - [`ui::views::map::marks`]: the grid, the scale, the vehicles and their names
//!     - [`ui::views::scene`]: the 3D kind: the values at the time shown, the picture, and what the camera follows
//!       - [`ui::views::scene::camera`]: the camera: by hand, on to what it follows, back to the whole flight
//!       - [`ui::views::scene::controls`]: the pointer and the buttons that move the camera
//!       - [`ui::views::scene::frame`]: one frame: the path, the picture asked for, what is written over it
//!       - [`ui::views::scene::jump`]: the picture dark around a jump of the data
//!       - [`ui::views::scene::kept`]: what a view keeps from one frame to the next
//!       - [`ui::views::scene::selection`]: the Selection panel's part
//!       - [`ui::views::scene::devices`]: the sources a flight's values are read from
//!       - [`ui::views::scene::marks`]: what is written over the path flown, and what is under the pointer
//!       - [`ui::views::scene::path`]: the path flown, with the color of its wall at each moment
//!       - [`ui::views::scene::versus`]: how two flights are apart, and a mark at each
//!     - [`ui::views::table`]: the table kind: a row for each distinct time, scrolled by time, with the marked row, live follow, selection and copy
//!       - [`ui::views::table::grid`]: the columns, and their merge into rows
//!       - [`ui::views::table::geometry`]: where the header, the rows, the scrollbar and the columns are
//!       - [`ui::views::table::scroll`]: the top row, moved by the wheel, the keys, the scrollbar, the marked row and live data
//!       - [`ui::views::table::select`]: the rows the user chose, and what copying them gives
//!       - [`ui::views::table::rows`]: the rows drawn
//!       - [`ui::views::table::seen`](ui::views::table): what a test sees of the last frame
//!       - [`ui::views::table::columns`]: how wide each column is: for its name, its unit and its longest value
//!       - [`ui::views::table::header`]: the header: names with their units under them, on two lines where one has no room, and each column's menu
//!       - [`ui::views::table::tests`](ui::views): the column widths and the copied text
//!     - [`ui::views::xy`]: the XY kind: pairs as points, a line or a density
//!       - [`ui::views::xy::frame`]: the values at the edges of the area, equal aspect, and the way between values and points
//!       - [`ui::views::xy::draw`]: the axes, the limit lines, the points and lines
//!       - [`ui::views::xy::density`]: the pictures of the densities
//!       - [`ui::views::xy::hover`]: the pair or the cell under the pointer
//!       - [`ui::views::xy::selection`]: the Selection panel's part
//!       - [`ui::views::xy::seen`](ui::views::xy): what the last frame drew, for the tests
//!       - [`ui::views::xy::pairs`]: the pairs worked out a few milliseconds a frame into a grid of counts and up to 100 000 points
//!       - [`ui::views::xy::tests`](ui::views): the fit of the axes, the frame and the density of ten million pairs
//!     - [`ui::views::terminal`]: a live source's terminal, a tab of the dock: raw lines, modes, and the send row of a serial port
//!     - [`ui::views::plot`]: the plot kind: lanes of channels over time
//!       - [`ui::views::plot::scale`]: time and value mapping, tick placement
//!       - [`ui::views::plot::axes`]: the grid and the labels of both axes, and their names
//!       - [`ui::views::plot::text`]: how the plot writes numbers and times
//!       - [`ui::views::plot::grouped`]: the lanes way of drawing a plot: a lane per unit or kind, with a legend column
//!         - [`ui::views::plot::grouped::lanes`]: what a lane is, and the values it shows
//!         - [`ui::views::plot::grouped::plan`]: what the plot is made of and where it goes, before anything is drawn
//!         - [`ui::views::plot::grouped::number`](ui::views::plot::grouped): a lane of numbers
//!         - [`ui::views::plot::grouped::absent`](ui::views::plot::grouped): the channels that are missing or have no room
//!         - [`ui::views::plot::grouped::menu`](ui::views::plot::grouped): the right-click menu
//!         - [`ui::views::plot::grouped::entries`]: the legend column at the left of the lanes
//!         - [`ui::views::plot::grouped::titles`]: the legend of a lane by channel: its title, and the values beside each other
//!         - [`ui::views::plot::grouped::space`]: where the lanes and the parts of their legend go
//!       - [`ui::views::plot::role`]: whose a trace is when two flights are compared: its color and its name
//!       - [`ui::views::plot::area`]: the area between a difference and zero
//!       - [`ui::views::plot::marks`]: the measurement cursors' lines and tags, drawn once for both ways of drawing a plot
//!       - [`ui::views::plot::measure`]: the table under a plot between its cursors: the statistics of each channel, the by-time and by-sample switch, Ctrl C
//!         - [`ui::views::plot::measure::tests`](ui::views::plot): the table's tests
//!       - [`ui::views::plot::alert_marks`]: when a channel was outside its limits, as a line on a plot and on the timeline
//!       - [`ui::views::plot::events`]: a run's events on a plot: lines and bands, labels, merged marks, hover and the menu's Add event here
//!       - [`ui::views::plot::rows`]: the on/off and state rows of grouped lanes
//!         - [`ui::views::plot::rows::pieces`]: what there is to draw: runs, busy stretches, no data
//!         - [`ui::views::plot::rows::bars`]: a row as bands
//!         - [`ui::views::plot::rows::steps`]: a row as a stepping line
//!         - [`ui::views::plot::rows::menu`]: the highlights and colors in the legend menu
//!       - [`ui::views::plot::legend`]: what both drawings share in their legends: dash or dot markers, text cut to its room, the hover box
//!       - [`ui::views::plot::legend_grid`](ui::views::plot): the columns of a legend above a plot, which stay put while the values change
//!       - [`ui::views::plot::panel`]: a plot panel: gestures, axis, cursors and hover
//!       - [`ui::views::plot::overlay`]: the plot in one area: gutters, grid, cursors, hover and the value axis's gestures
//!         - [`ui::views::plot::overlay::entries`]: the legend above the area
//!       - [`ui::views::plot::prepared`]: a plot's channels made ready to draw, and what a legend reads of them
//!       - [`ui::views::plot::frame`]: an area with its two axes, and the value range it shows
//!       - [`ui::views::plot::strip`]: a trace of many samples as triangles, in memory used again from frame to frame
//!       - [`ui::views::plot::trace`]: a channel's trace: lines, strips over many samples, steps, dashes and dots
//!       - [`ui::views::plot::gaps`]: the stretches where nothing drawn has data, hatched
//!       - [`ui::views::plot::menu`]: a plot's right-click menu, for both ways of drawing
//!       - [`ui::views::plot::testing`](ui::views::plot): the small channels and the painted area the tests of the parts share
//!       - [`ui::views::plot::paint`]: the strokes, sizes and shades the parts of a plot share
//!       - [`ui::views::plot::settings`]: a plot's settings as menu and panel sections: popup, color and width, highlight and state colors, legend and hover, value range
//!       - [`ui::views::plot::limits`]: the dashed lines at a plot's limits, in lanes and in an overlay
//!       - [`ui::views::plot::selection`]: what the Selection panel shows for a plot: Channels, Value axis, Display
//!   - [`ui::widgets`]: reusable pieces that know nothing about the application
//!     - [`ui::widgets::axis`]: round value-axis ticks and their labels
//!     - [`ui::widgets::button`]: the icon button
//!     - [`ui::widgets::chrome`]: panel title rows and content margins
//!     - [`ui::widgets::color`]: the color square and its popover of pale sets and a custom picker
//!     - [`ui::widgets::field`]: text fields and list boxes, each with a name
//!     - [`ui::widgets::icon`]: the embedded SVG icons
//!     - [`ui::widgets::line`]: one line of text in the room it has: its width, and cut with `…`
//!     - [`ui::widgets::logo`]: Octant's mark, drawn in the active palette
//!     - [`ui::widgets::note`]: words over a view that is a picture
//!     - [`ui::widgets::popup`]: a small form over a panel, for one thing the user pointed at
//!     - [`ui::widgets::scale`]: the scale of a graph of live data, which holds still as long as it can
//!     - [`ui::widgets::scroll`]: names for the bars of scroll areas
//!     - [`ui::widgets::steady`]: room that keeps changing text from moving its neighbors
//!   - [`ui::theme_transition`]: the cross-fade between the dark and the light theme
//!   - [`ui::format`]: values as they read on screen: the shared numbers and paths
//!   - [`ui::shortcuts`]: the keyboard shortcuts and how the app writes them
//!   - [`ui::traces`]: the points of the channels a drawing shows, kept from one frame to the next
//! - [`theme`]: colors, type and sizes, and their installation into egui
//!   - [`theme::palette`]: every color, in a dark and a light palette
//!   - [`theme::typography`]: the type scale and bundled fonts
//!   - [`theme::sizing`]: shared layout dimensions
//!
//! `app/src/main.rs` and the test-only files under `app/src/tests/` and
//! `app/tests/` have no page here. The binary shares the library's name, so
//! rustdoc skips it.
//!
//! ## Architecture
//!
//! Dependencies point one way, from the process entry point down to the
//! core. Nothing below `app` knows the layer above it, and `app/tests/layers.rs`
//! fails when the state, the interface or the theme does. `docs/ARCHITECTURE.md`
//! describes the architecture and the decisions behind it.
//!
//! ```mermaid
//! flowchart LR
//!     MAIN["main.rs<br/>cli · exit codes"] --> APP["app<br/>OctantApp frame loop"]
//!     APP -->|renders| UI["ui<br/>regions · dock · views · widgets"]
//!     APP -->|applies intents| STATE["state<br/>AppState · Intent · apply() · receive()"]
//!     APP -->|runs commands| FILES["files<br/>dialogs · loads on worker threads"]
//!     FILES -->|load events| STATE
//!     FILES -->|reads · writes| WORKSPACE["workspace_file<br/>versioned JSON document"]
//!     FILES -->|csv::import| ORIGIN["octant_origin<br/>CSV import · Channel · Timestamp<br/>TimeWindow · lod"]
//!     UI -. reads .-> STATE
//!     UI -->|lod queries| ORIGIN
//!     UI --> THEME["theme<br/>palette · type · sizing"]
//! ```
//!
//! [`numbers`], [`parallel`] and [`paths`] are shared helpers outside the layers: the
//! state, the workspace file and the interface use them without depending on
//! one another.
//!
//! ## Data flow
//!
//! State flows down into the regions; user actions flow back up as intents.
//! Only [`AppState::apply`](state::AppState::apply) changes state.
//!
//! ```mermaid
//! flowchart LR
//!     state[("AppState")] -- "&AppState" --> regions["ui::regions"]
//!     regions -- "Vec<Intent>" --> apply["AppState::apply"]
//!     apply -- "mutates" --> state
//! ```
//!
//! ## Testing
//!
//! | Layer | How it is tested |
//! |---|---|
//! | `octant-origin` | unit tests, property tests of every invariant and of the CSV parser, doc-tests |
//! | [`state`] | unit tests of every intent, without a window |
//! | [`cli`], [`theme`], pure `ui` helpers | unit tests |
//! | whole shell (`app/src/tests/`) | headless GUI tests (`egui_kittest`): pixel snapshots of the shell (dark and light, 100 % and 125 %), and simulated clicks |
//! | every source file | `app/tests/source_headers.rs` checks this header standard (`docs/DOCUMENTATION.md`) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod app;
mod app_icon;
pub mod cli;
mod crash;
mod devices;
mod differences;
mod disk;
mod drawing;
mod export;
mod files;
mod frame_time;
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub mod fuzzing;
mod live;
mod logging;
mod map_host;
mod numbers;
mod parallel;
mod paths;
mod picture;
mod recordings;
mod requests;
mod run_file;
mod scene_host;
mod settings;
mod state;
mod terminal_capture;
mod terminal_window;
mod terrain;
mod theme;
mod ui;
mod worker;
mod workspace_file;

#[cfg(test)]
mod tests;

/// Opens the workbench and runs Octant until it is closed.
///
/// # Errors
///
/// Returns an error if the window or the graphics context cannot be created.
pub fn run(options: cli::RunOptions) -> eframe::Result {
    logging::init();
    crash::watch();
    app::run(options)
}
