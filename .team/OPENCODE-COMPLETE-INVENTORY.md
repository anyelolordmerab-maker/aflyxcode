# Inventario completo verificable de OpenCode 2.4.3

Fuente: binario real `opencode-243` (`--help` y `<subcomando> --help`) y código TS congelado v2.4.3 en `~/opencode-rs-termux-clone/reference/`. No se usa el rewrite Rust del clon ni memoria.

Fecha: 2026-12-13.

## Cobertura

- CLI: 73 entradas únicas de ayuda (incluye flags y subcomandos).
- Keybinds TUI: 250 acciones en `tui/src/config/keybind.ts`.
- Diálogos TUI: 27 en `tui/src/component/dialog-*.tsx`.
- Componentes TUI: 53 en `tui/src/component/*.tsx`.
- Tools nativas: 26 en `core/src/tool/plugin/*.ts`.
- Servidor: 195 operaciones en `contracts/compat-2.4.3.json`.

## Ayuda real completa del binario

```text
===== opencode <root> --help =====
DESCRIPTION
  OpenCode command line interface

USAGE
  opencode <subcommand> [flags] [<directory>]

ARGUMENTS
  directory string    Directory to start OpenCode in (optional)

FLAGS
  --standalone            Run with a private server instead of the background service
  --server string         Connect to a server URL instead of the background service
  --auto                  Auto-approve permissions that are not explicitly denied
  --continue, -c          Continue the last session
  --session, -s string    Session ID to continue, or to create if it does not exist
  --prompt string         Prompt to use

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)

SUBCOMMANDS
  upgrade, update    Upgrade OpenCode to the latest or a specific version
  uninstall          Uninstall OpenCode, keeping session data, configuration, and state
  acp                Start an Agent Client Protocol server
  api                Make a request to the running server
  debug              Debugging and troubleshooting tools
  auth               manage integrations and credentials
  mcp                Manage MCP (Model Context Protocol) servers
  plugin             Manage plugins
  models             List all available models
  stats              Show shareable usage statistics
  mini               Start the minimal interactive interface
  run                Run OpenCode with a message
  session            Manage sessions
  service            Manage the background server
  reload             Reload configuration
  machine            Manage remote machines
  pair               Print one-time links to connect a browser or app
  serve              Start the v2 API and web server
===== opencode upgrade --help =====
DESCRIPTION
  Upgrade OpenCode to the latest or a specific version

USAGE
  opencode upgrade [flags] [<target>]

ARGUMENTS
  target string    Version to upgrade to (with or without a leading v) (optional)

FLAGS
  --method, -m choice    Installation method to use (choices: curl, npm, pnpm, bun, yarn, vp, brew, winget)

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
===== opencode uninstall --help =====
DESCRIPTION
  Uninstall OpenCode, keeping session data, configuration, and state

USAGE
  opencode uninstall [flags]

FLAGS
  --dry-run      Show what would be removed without removing
  --force, -f    Skip confirmation prompts

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
===== opencode acp --help =====
DESCRIPTION
  Start an Agent Client Protocol server

USAGE
  opencode acp [flags]

FLAGS
  --login    Run auth login instead of starting the server

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
===== opencode api --help =====
DESCRIPTION
  Make a request to the running server

USAGE
  opencode api [flags] <operation | method path...>

ARGUMENTS
  operation | method path... string OpenAPI operation ID, or an HTTP method followed by a path

FLAGS
  --data, -d string      Request body
  --header, -H string    Request header in name:value form
  --param key=value      OpenAPI path or query parameter

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service
===== opencode debug --help =====
DESCRIPTION
  Debugging and troubleshooting tools

USAGE
  opencode debug <subcommand> [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)

SUBCOMMANDS
  agents       List all agents
  config       List configuration sources
  heap-dump    Write a heap snapshot of the running server and print its path
  paths        Show global paths (data, config, cache, state)
===== opencode auth --help =====
DESCRIPTION
  manage integrations and credentials

USAGE
  opencode auth <subcommand> [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service

SUBCOMMANDS
  list      list integrations and credentials
  login     connect an integration
  logout    log out of a saved account
  export    print stored credentials, including secrets, as JSON
  import    import credentials exported by auth export
  switch    switch the active account for an integration
===== opencode mcp --help =====
DESCRIPTION
  Manage MCP (Model Context Protocol) servers

USAGE
  opencode mcp <subcommand> [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)

SUBCOMMANDS
  list      List configured MCP servers and their status
  add       Add an MCP server to your configuration
  auth      Authenticate with an OAuth-capable remote MCP server
  logout    Remove stored OAuth credentials for an MCP server
===== opencode plugin --help =====
DESCRIPTION
  Manage plugins

USAGE
  opencode plugin <subcommand> [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)

SUBCOMMANDS
  list      List plugins
  add       Install a plugin and add it to the global configuration
  check     Check package plugins for updates
  update    Update package plugins
  remove    Remove a plugin from global configuration
===== opencode models --help =====
DESCRIPTION
  List all available models

USAGE
  opencode models [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service
===== opencode stats --help =====
DESCRIPTION
  Show shareable usage statistics

USAGE
  opencode stats [flags]

FLAGS
  --days integer      Show the last N days; 0 means today
  --year integer      Show a calendar year
  --all               Show lifetime statistics
  --project string    Filter by project ID, or use "." for the current project
  --models            Show model usage
  --tools             Show tool reliability
  --cost              Show cost and token details
  --full              Show every detailed section
  --limit integer     Number of rows in detailed sections
  --json              Output statistics as JSON

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service
===== opencode mini --help =====
DESCRIPTION
  Start the minimal interactive interface

USAGE
  opencode mini [flags]

FLAGS
  --continue, -c            Continue the last session
  --session, -s string      Session ID to continue, or to create if it does not exist
  --fork                    Fork the session when continuing
  --replay                  Restore session history on resume and resize (disable with --no-replay)
  --replay-limit integer    Limit replay to the newest N messages (default: 200)
  --model, -m string        Model to use in the format provider/model
  --agent string            Agent to use
  --prompt string           Prompt to use

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service
===== opencode run --help =====
DESCRIPTION
  Run OpenCode with a message

USAGE
  opencode run [flags] [<message...>]

ARGUMENTS
  message... string    Message to send (optional)

FLAGS
  --continue, -c            Continue the last session
  --session, -s string      Session ID to continue, or to create if it does not exist
  --fork                    Fork the session before continuing
  --worktree, -w [=name]    Start a new session in a new git worktree, optionally with this name
  --model, -m string        Model to use in the format provider/model#variant
  --agent string            Agent to use
  --format choice           Output format (choices: default, json)
  --file, -f string         File to attach to the message
  --title string            Session title
  --archived                Create the session archived so it stays out of session lists (useful for scripted or CI runs)
  --thinking                Show thinking blocks
  --auto                    Auto-approve permissions that are not explicitly denied

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service
===== opencode session --help =====
DESCRIPTION
  Manage sessions

USAGE
  opencode session <subcommand> [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service

SUBCOMMANDS
  list      List top-level sessions in the current project, newest first
  delete    Delete a session and its child sessions
  export    Export session data as JSON
  import    Import session data from a JSON file or URL
===== opencode service --help =====
DESCRIPTION
  Manage the background server

USAGE
  opencode service <subcommand> [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)

SUBCOMMANDS
  start      Start the background server
  restart    Restart the background server
  status     Show background server status
  stop       Stop the background server
  get        Get service configuration
  set        Set service configuration
  unset      Unset service configuration
===== opencode reload --help =====
DESCRIPTION
  Reload configuration

USAGE
  opencode reload [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service
===== opencode machine --help =====
DESCRIPTION
  Manage remote machines

USAGE
  opencode machine <subcommand> [flags]

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
  --standalone                                                        Run with a private server instead of the background service
  --server string                                                     Connect to a server URL instead of the background service

SUBCOMMANDS
  add       Add a machine and print a one-time join string
  list      List machines
  remove    Remove a machine
===== opencode pair --help =====
DESCRIPTION
  Print one-time links to connect a browser or app

USAGE
  opencode pair [flags]

FLAGS
  --url string    Use an external HTTP(S) server URL in pairing links
  --remote        Pair through the OpenTunnel remote address, enabling remote access if needed (exposes the server to the internet)
  --yes, -y       Accept exposing the server to the internet when --remote enables remote access for the first time (required without an interactive terminal)

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
===== opencode serve --help =====
DESCRIPTION
  Start the v2 API and web server

USAGE
  opencode serve [flags]

FLAGS
  --hostname string    
  --port integer       
  --cors string        Additional allowed CORS origin (repeat for multiple origins)
  --service            
  --stdio              

GLOBAL FLAGS
  --help, -h                                                          Show help information
  --version, -v                                                       Show version information
  --wizard                                                            Start wizard mode for a command
  --completions <bash|zsh|fish|powershell|sh|pwsh>                    Print shell completion script (choices: bash, zsh, fish, powershell, sh, pwsh)
  --log-level <all|trace|debug|info|warn|warning|error|fatal|none>    Sets the minimum log level (choices: all, trace, debug, info, warn, warning, error, fatal, none)
  --print-logs                                                        Print logs to stderr (server logs require --standalone)
```

## Keybinds exactos (`tui/src/config/keybind.ts`)

| Acción | Teclas | Descripción |
|---|---|---|
| `app.exit` | `"ctrl+c,ctrl+d,<leader>q"` | Exit the application |
| `app.clear` | `"ctrl+l"` | Clear the screen in mini |
| `app.debug` | `"none"` | Toggle debug panel |
| `app.console` | `"none"` | Toggle console |
| `app.scrap` | `"none"` | Open scrap screen |
| `app.toggle.animations` | `"none"` | Toggle animations |
| `app.toggle.file_context` | `"none"` | Toggle file context |
| `app.toggle.diffwrap` | `"none"` | Toggle diff wrapping |
| `app.toggle.paste_summary` | `"none"` | Toggle paste summary |
| `command.palette.show` | `"ctrl+p"` | List available commands |
| `help.show` | `"none"` | Open help dialog |
| `docs.open` | `"none"` | Open documentation |
| `opencode.settings` | `"none"` | Open settings |
| `server.pair` | `"none"` | Pair device |
| `service.restart` | `"none"` | Restart service |
| `location.reload` | `"none"` | Reload configuration |
| `diff.open` | `"none"` | Open diff viewer |
| `diff.close` | `"escape,q"` | Close diff viewer |
| `diff.down` | `"j,down"` | Move diff viewer down |
| `diff.up` | `"k,up"` | Move diff viewer up |
| `diff.page.down` | `"pagedown,ctrl+f"` | Page diff viewer down |
| `diff.page.up` | `"pageup,ctrl+b"` | Page diff viewer up |
| `diff.half_page.down` | `"ctrl+d"` | Scroll diff viewer down half a page |
| `diff.half_page.up` | `"ctrl+u"` | Scroll diff viewer up half a page |
| `diff.first` | `"gg,home"` | Go to the start of the diff |
| `diff.last` | `"shift+g,end"` | Go to the end of the diff |
| `diff.toggle` | `"none"` | Deprecated: file tree is mouse-controlled |
| `diff.expand` | `"none"` | Deprecated: file tree is mouse-controlled |
| `diff.expand_all` | `"none"` | Deprecated: file tree is mouse-controlled |
| `diff.collapse` | `"none"` | Deprecated: file tree is mouse-controlled |
| `diff.switch_focus` | `"none"` | Deprecated: keyboard navigation always controls the diff |
| `diff.next_hunk` | `"]"` | Jump to next diff hunk |
| `diff.previous_hunk` | `"["` | Jump to previous diff hunk |
| `diff.next_file` | `"n,alt+down"` | Jump to next diff file |
| `diff.previous_file` | `"p,alt+up"` | Jump to previous diff file |
| `diff.toggle_file_tree` | `"b"` | Toggle diff viewer file tree |
| `diff.single_patch` | `"s"` | Toggle single patch view |
| `diff.switch_source` | `"d"` | Switch diff viewer source |
| `diff.toggle_view` | `"v"` | Toggle diff viewer split or unified view |
| `diff.toggle_fullscreen` | `"f"` | Toggle diff viewer full screen |
| `diff.mark_reviewed` | `"m"` | Toggle selected diff file reviewed |
| `diff.help` | `"?,shift+?,shift+/"` | Show more diff viewer shortcuts |
| `prompt.editor` | `"<leader>e"` | Open external editor |
| `theme.switch` | `"none"` | List available themes |
| `theme.switch_mode` | `"none"` | Switch between light and dark theme mode |
| `theme.mode.lock` | `"none"` | Lock or unlock theme mode |
| `session.sidebar.toggle` | `"<leader>b"` | Toggle sidebar |
| `pane.focus.left` | `"<leader>left"` | Focus session pane |
| `pane.focus.right` | `"<leader>right"` | Focus right pane |
| `terminal.select` | `"<leader>down"` | Select terminal |
| `terminal.toggle` | `"<leader>t"` | Toggle terminal pane |
| `terminal.close` | `"<leader>up"` | Close terminal pane |
| `session.toggle.scrollbar` | `"none"` | Toggle session scrollbar |
| `opencode.status` | `"<leader>s"` | View status |
| `opencode.debug` | `"none"` | View debug info |
| `session.export` | `"<leader>x"` | Export session to editor |
| `session.copy` | `"none"` | Copy session transcript |
| `session.copy.id` | `"none"` | Copy session ID |
| `session.move` | `"none"` | Manage workspaces |
| `session.new` | `"<leader>n"` | Create a new session |
| `session.list` | `"<leader>l"` | List all sessions |
| `open.menu` | `"ctrl+o"` | Open recent sessions and projects |
| `session.tab.next` | `"ctrl+tab,alt+down"` | Switch to next open session tab |
| `session.tab.previous` | `"ctrl+shift+tab,alt+up"` | Switch to previous open session tab |
| `session.tab.history.back` | `"none"` | Go back in session tab history |
| `session.tab.history.forward` | `"ctrl+i"` | Go forward in session tab history |
| `session.tab.next_unread` | `"alt+shift+down"` | Switch to next unread session tab |
| `session.tab.previous_unread` | `"alt+shift+up"` | Switch to previous unread session tab |
| `session.tab.close` | `"<leader>w"` | Close current session tab |
| `session.tab.reopen` | `"ctrl+shift+t"` | Reopen last closed session tab |
| `session.timeline` | `"<leader>g"` | Show session timeline |
| `session.find` | `"<leader>f,super+f"` | Find in session |
| `session.fork` | `"none"` | Fork session from message |
| `session.rename` | `"ctrl+r"` | Rename session |
| `session.delete` | `"ctrl+d"` | Delete session |
| `session.share` | `"none"` | Deprecated: session sharing was removed |
| `session.unshare` | `"none"` | Deprecated: session sharing was removed |
| `session.interrupt` | `"escape"` | Interrupt current session |
| `session.background` | `"ctrl+b"` | Background blocking session tools |
| `session.compact` | `"<leader>c"` | Compact the session |
| `session.aside` | `"none"` | Ask a side question |
| `session.cd` | `"none"` | Change working directory |
| `session.queued_prompts` | `"<leader>q"` | Manage queued prompts |
| `queued_prompt.undo` | `"ctrl+u"` | Undo queued prompt |
| `queued_prompt.delete` | `"ctrl+d"` | Delete queued prompt |
| `session.toggle.exploration_grouping` | `"none"` | Toggle related tool call grouping |
| `session.verbosity.cycle` | `"none"` | Cycle transcript verbosity |
| `session.child.first` | `"down"` | Toggle subagent picker |
| `session.child.next` | `"right"` | Go to next child session |
| `session.child.previous` | `"left"` | Go to previous child session |
| `session.parent` | `"up"` | Go to parent session |
| `session.pin.toggle` | `"ctrl+f"` | Pin or unpin session in the session list |
| `session.quick_switch.1` | `"<leader>1"` | Switch to session in quick slot 1 |
| `session.quick_switch.2` | `"<leader>2"` | Switch to session in quick slot 2 |
| `session.quick_switch.3` | `"<leader>3"` | Switch to session in quick slot 3 |
| `session.quick_switch.4` | `"<leader>4"` | Switch to session in quick slot 4 |
| `session.quick_switch.5` | `"<leader>5"` | Switch to session in quick slot 5 |
| `session.quick_switch.6` | `"<leader>6"` | Switch to session in quick slot 6 |
| `session.quick_switch.7` | `"<leader>7"` | Switch to session in quick slot 7 |
| `session.quick_switch.8` | `"<leader>8"` | Switch to session in quick slot 8 |
| `session.quick_switch.9` | `"<leader>9"` | Switch to session in quick slot 9 |
| `session.tab.select.1` | `"<leader>1,ctrl+1"` | Switch to session tab 1 |
| `session.tab.select.2` | `"<leader>2,ctrl+2"` | Switch to session tab 2 |
| `session.tab.select.3` | `"<leader>3,ctrl+3"` | Switch to session tab 3 |
| `session.tab.select.4` | `"<leader>4,ctrl+4"` | Switch to session tab 4 |
| `session.tab.select.5` | `"<leader>5,ctrl+5"` | Switch to session tab 5 |
| `session.tab.select.6` | `"<leader>6,ctrl+6"` | Switch to session tab 6 |
| `session.tab.select.7` | `"<leader>7,ctrl+7"` | Switch to session tab 7 |
| `session.tab.select.8` | `"<leader>8,ctrl+8"` | Switch to session tab 8 |
| `session.tab.select.9` | `"<leader>9,ctrl+9"` | Switch to session tab 9 |
| `session.tab.select.10` | `"<leader>0,ctrl+0"` | Switch to session tab 10 |
| `stash.delete` | `"ctrl+d"` | Delete stash entry |
| `model.dialog.provider` | `"ctrl+a"` | Open provider list from model dialog |
| `model.dialog.favorite` | `"ctrl+f"` | Toggle model favorite status |
| `model.dialog.usage` | `"ctrl+u"` | Open usage limits from model dialog |
| `model.list` | `"<leader>m"` | List available models |
| `model.cycle_recent` | `"f2"` | Next recently used model |
| `model.cycle_recent_reverse` | `"shift+f2"` | Previous recently used model |
| `model.cycle_favorite` | `"none"` | Next favorite model |
| `model.cycle_favorite_reverse` | `"none"` | Previous favorite model |
| `mcp.list` | `"none"` | List MCP servers |
| `usage.show` | `"none"` | View usage limits |
| `provider.connect` | `"none"` | Connect integration |
| `agent.list` | `"<leader>a"` | List agents |
| `agent.cycle` | `"shift+tab"` | Next agent |
| `agent.cycle.reverse` | `"none"` | Previous agent |
| `variant.cycle` | `"ctrl+t"` | Cycle model variants |
| `variant.list` | `"none"` | List model variants |
| `speed.cycle` | `"none"` | Cycle model speeds |
| `speed.list` | `"none"` | List model speeds |
| `session.page.up` | `"pageup,ctrl+alt+b,kppageup"` | Scroll messages up by one page |
| `session.page.down` | `"pagedown,ctrl+alt+f,kppagedown"` | Scroll messages down by one page |
| `session.line.up` | `"ctrl+alt+y"` | Scroll messages up by one line |
| `session.line.down` | `"ctrl+alt+e"` | Scroll messages down by one line |
| `session.half.page.up` | `"ctrl+alt+u"` | Scroll messages up by half page |
| `session.half.page.down` | `"ctrl+alt+d"` | Scroll messages down by half page |
| `session.first` | `"ctrl+g,home,alt+home,kphome"` | Navigate to first message |
| `session.last` | `"ctrl+alt+g,end,kpend"` | Navigate to last message |
| `session.message.next` | `"none"` | Navigate to next message |
| `session.message.previous` | `"none"` | Navigate to previous message |
| `session.message.user.next` | `"none"` | Navigate to next user message |
| `session.message.user.previous` | `"none"` | Navigate to previous user message |
| `session.messages_last_user` | `"alt+end"` | Navigate to last user message |
| `messages.copy` | `"<leader>y"` | Copy message |
| `session.undo` | `"<leader>u"` | Undo message |
| `session.redo` | `"<leader>r"` | Redo message |
| `session.toggle.thinking` | `"none"` | Toggle thinking blocks visibility |
| `prompt.submit` | `"none"` | Submit prompt |
| `prompt.queue` | `"<leader>return"` | Queue prompt |
| `prompt.editor_context.clear` | `"none"` | Clear editor context |
| `prompt.images.view` | `"<leader>i"` | View image attachments |
| `prompt.skills` | `"none"` | Open skill selector |
| `prompt.stash` | `"none"` | Stash prompt |
| `prompt.stash.pop` | `"none"` | Pop stashed prompt |
| `prompt.stash.list` | `"none"` | List stashed prompts |
| `prompt.clear` | `"ctrl+c"` | Clear input field |
| `prompt.paste` | `{ key: "ctrl+v", preventDefault: false }` | Paste from clipboard |
| `input.submit` | `"return"` | Submit input |
| `input.newline` | `"shift+return,ctrl+return,alt+return,ctrl+j"` | Insert newline in input |
| `input.move.left` | `"left,ctrl+b"` | Move cursor left in input |
| `input.move.right` | `"right,ctrl+f"` | Move cursor right in input |
| `input.move.up` | `"up"` | Move cursor up in input |
| `input.move.down` | `"down"` | Move cursor down in input |
| `input.select.left` | `"shift+left"` | Select left in input |
| `input.select.right` | `"shift+right"` | Select right in input |
| `input.select.up` | `"shift+up"` | Select up in input |
| `input.select.down` | `"shift+down"` | Select down in input |
| `input.line.home` | `"ctrl+a"` | Move to start of line in input |
| `input.line.end` | `"ctrl+e"` | Move to end of line in input |
| `input.select.line.home` | `"ctrl+shift+a"` | Select to start of line in input |
| `input.select.line.end` | `"ctrl+shift+e"` | Select to end of line in input |
| `input.visual.line.home` | `"alt+a"` | Move to start of visual line in input |
| `input.visual.line.end` | `"alt+e"` | Move to end of visual line in input |
| `input.select.visual.line.home` | `"alt+shift+a"` | Select to start of visual line in input |
| `input.select.visual.line.end` | `"alt+shift+e"` | Select to end of visual line in input |
| `input.buffer.home` | `"none"` | Move to start of buffer in input |
| `input.buffer.end` | `"none"` | Move to end of buffer in input |
| `input.select.buffer.home` | `"shift+home"` | Select to start of buffer in input |
| `input.select.buffer.end` | `"shift+end"` | Select to end of buffer in input |
| `input.delete.line` | `"ctrl+shift+d"` | Delete line in input |
| `input.delete.to.line.end` | `"ctrl+k"` | Delete to end of line in input |
| `input.delete.to.line.start` | `"ctrl+u"` | Delete to start of line in input |
| `input.backspace` | `"backspace,shift+backspace"` | Backspace in input |
| `input.delete` | `"ctrl+d,delete,shift+delete"` | Delete character in input |
| `input.undo` | `"ctrl+-,super+z"` | Undo in input |
| `input.redo` | `"ctrl+.,super+shift+z"` | Redo in input |
| `input.word.forward` | `"alt+f,alt+right,ctrl+right"` | Move word forward in input |
| `input.word.backward` | `"alt+b,alt+left,ctrl+left"` | Move word backward in input |
| `input.select.word.forward` | `"alt+shift+f,alt+shift+right"` | Select word forward in input |
| `input.select.word.backward` | `"alt+shift+b,alt+shift+left"` | Select word backward in input |
| `input.delete.word.forward` | `"alt+d,alt+delete,ctrl+delete"` | Delete word forward in input |
| `input.delete.word.backward` | `"ctrl+w,ctrl+backspace,alt+backspace"` | Delete word backward in input |
| `input.select.all` | `"super+a"` | Select all in input |
| `prompt.history.previous` | `"up"` | Previous history item |
| `prompt.history.next` | `"down"` | Next history item |
| `composer.subagent.up` | `"up"` | Previous subagent |
| `composer.subagent.down` | `"down"` | Next subagent |
| `composer.subagent.select` | `"return"` | Navigate to subagent |
| `composer.subagent.interrupt` | `"ctrl+d"` | Interrupt subagent |
| `composer.shell.up` | `"up"` | Previous shell |
| `composer.shell.down` | `"down"` | Next shell |
| `composer.shell.select` | `"return"` | View shell output |
| `composer.shell.kill` | `"ctrl+d"` | Kill shell command |
| `composer.script.up` | `"up"` | Previous script |
| `composer.script.down` | `"down"` | Next script |
| `composer.script.cancel` | `"ctrl+d"` | Cancel script |
| `composer.terminal.up` | `"up,k"` | Previous terminal |
| `composer.terminal.down` | `"down,j"` | Next terminal |
| `composer.terminal.select` | `"return"` | Select terminal |
| `dialog.select.prev` | `"up,ctrl+p"` | Move to previous dialog item |
| `dialog.select.next` | `"down,ctrl+n"` | Move to next dialog item |
| `dialog.select.page_up` | `"pageup"` | Move up one page in dialog |
| `dialog.select.page_down` | `"pagedown"` | Move down one page in dialog |
| `dialog.select.home` | `"home"` | Move to first dialog item |
| `dialog.select.end` | `"end"` | Move to last dialog item |
| `dialog.select.submit` | `"return"` | Submit selected dialog item |
| `dialog.prompt.submit` | `"return"` | Submit dialog prompt |
| `dialog.integration.rename` | `"ctrl+r"` | Rename integration account |
| `dialog.integration.delete` | `"ctrl+d"` | Delete integration account |
| `dialog.integration.copy` | `"tab"` | Copy authorization link |
| `dialog.worktree.generate` | `"tab"` | Generate worktree name |
| `dialog.move_session.new` | `"ctrl+a"` | New worktree |
| `dialog.move_session.move` | `"ctrl+m"` | Move session to worktree |
| `dialog.move_session.delete` | `"ctrl+d"` | Delete worktree |
| `dialog.move_session.refresh` | `"ctrl+r"` | Refresh worktrees |
| `prompt.autocomplete.prev` | `"up,ctrl+p"` | Move to previous autocomplete item |
| `prompt.autocomplete.next` | `"down,ctrl+n"` | Move to next autocomplete item |
| `prompt.autocomplete.hide` | `"escape"` | Hide autocomplete |
| `prompt.autocomplete.select` | `"return"` | Select autocomplete item |
| `prompt.autocomplete.complete` | `"tab"` | Complete autocomplete item |
| `permission.prompt.fullscreen` | `"ctrl+f"` | Toggle permission prompt fullscreen |
| `plugins.toggle` | `"return"` | Toggle plugin |
| `dialog.mcp.toggle` | `"space"` | Toggle MCP server |
| `dialog.plugins.error` | `"space"` | View plugin error |
| `dialog.plugins.update` | `"ctrl+u"` | Update plugin from plugin dialog |
| `dialog.plugins.check` | `"ctrl+r"` | Check for plugin updates from plugin dialog |
| `terminal.suspend` | `"ctrl+z"` | Suspend terminal |
| `terminal.title.toggle` | `"none"` | Toggle terminal title |
| `plugins.list` | `"none"` | Open plugin manager dialog |
| `which-key.toggle` | `"ctrl+alt+k"` | Toggle which-key panel |
| `which-key.layout.toggle` | `"ctrl+alt+shift+k"` | Switch which-key layout |
| `which-key.pending.toggle` | `"ctrl+alt+shift+p"` | Toggle which-key pending preview |
| `which-key.group.previous` | `"ctrl+alt+left,ctrl+alt+["` | Previous which-key group |
| `which-key.group.next` | `"ctrl+alt+right,ctrl+alt+]"` | Next which-key group |
| `which-key.scroll.up` | `"ctrl+alt+up,ctrl+alt+p"` | Scroll which-key up |
| `which-key.scroll.down` | `"ctrl+alt+down,ctrl+alt+n"` | Scroll which-key down |
| `which-key.page.up` | `"ctrl+alt+pageup"` | Page which-key up |
| `which-key.page.down` | `"ctrl+alt+pagedown"` | Page which-key down |
| `which-key.home` | `"ctrl+alt+home"` | Jump to first which-key binding |
| `which-key.end` | `"ctrl+alt+end"` | Jump to last which-key binding |

## Diálogos TUI (27)

- `dialog-agent.tsx`
- `dialog-config.tsx`
- `dialog-debug.tsx`
- `dialog-error-details.tsx`
- `dialog-experiments.tsx`
- `dialog-go-upsell.tsx`
- `dialog-highlights.tsx`
- `dialog-image-preview.tsx`
- `dialog-integration.tsx`
- `dialog-mcp.tsx`
- `dialog-model-free.tsx`
- `dialog-model.tsx`
- `dialog-open.tsx`
- `dialog-pair.tsx`
- `dialog-session-list.tsx`
- `dialog-session-rename.tsx`
- `dialog-shell-output.tsx`
- `dialog-skill.tsx`
- `dialog-speed.tsx`
- `dialog-stash.tsx`
- `dialog-status.tsx`
- `dialog-theme-list.tsx`
- `dialog-update.tsx`
- `dialog-variant.tsx`
- `dialog-workspace-file-changes.tsx`
- `dialog-workspaces.tsx`
- `dialog-worktree-name.tsx`

## Componentes TUI

- `command-palette.tsx`
- `devtools-bar.tsx`
- `dialog-agent.tsx`
- `dialog-config.tsx`
- `dialog-debug.tsx`
- `dialog-error-details.tsx`
- `dialog-experiments.tsx`
- `dialog-go-upsell.tsx`
- `dialog-highlights.tsx`
- `dialog-image-preview.tsx`
- `dialog-integration.tsx`
- `dialog-mcp.tsx`
- `dialog-model-free.tsx`
- `dialog-model.tsx`
- `dialog-open.tsx`
- `dialog-pair.tsx`
- `dialog-session-list.tsx`
- `dialog-session-rename.tsx`
- `dialog-shell-output.tsx`
- `dialog-skill.tsx`
- `dialog-speed.tsx`
- `dialog-stash.tsx`
- `dialog-status.tsx`
- `dialog-theme-list.tsx`
- `dialog-update.tsx`
- `dialog-variant.tsx`
- `dialog-workspace-file-changes.tsx`
- `dialog-workspaces.tsx`
- `dialog-worktree-name.tsx`
- `error-component.tsx`
- `fade-in-text.tsx`
- `logo.tsx`
- `migration-overlay.tsx`
- `model-options.tsx`
- `one-cell-spinner.tsx`
- `panel-host.tsx`
- `patch-diff.tsx`
- `plugin-route-missing.tsx`
- `reconnecting.tsx`
- `retry-provider.tsx`
- `session-frame.tsx`
- `session-tabs-rail.tsx`
- `session-tabs.tsx`
- `shimmer-text.tsx`
- `spinner.tsx`
- `startup-loading.tsx`
- `tab-pulse.tsx`
- `terminal-pane.tsx`
- `theme-error-toast.tsx`
- `title-shimmer.tsx`
- `todo-item.tsx`
- `usage.tsx`
- `use-connected.tsx`

## Tools nativas (28)

- `artifact` → `core/src/tool/plugin/artifact.ts`
- `automation` → `core/src/tool/plugin/automation.ts`
- `cd` → `core/src/tool/plugin/cd.ts`
- `codemode-agents` → `core/src/tool/plugin/codemode-agents.ts`
- `edit` → `core/src/tool/plugin/edit.ts`
- `file-diff` → `core/src/tool/plugin/file-diff.ts`
- `glob` → `core/src/tool/plugin/glob.ts`
- `grep` → `core/src/tool/plugin/grep.ts`
- `image-generate` → `core/src/tool/plugin/image-generate.ts`
- `machine` → `core/src/tool/plugin/machine.ts`
- `mcp-events` → `core/src/tool/plugin/mcp-events.ts`
- `mcp-resource` → `core/src/tool/plugin/mcp-resource.ts`
- `opencode` → `core/src/tool/plugin/opencode.ts`
- `patch` → `core/src/tool/plugin/patch.ts`
- `question` → `core/src/tool/plugin/question.ts`
- `read` → `core/src/tool/plugin/read.ts`
- `session-interrupt` → `core/src/tool/plugin/session-interrupt.ts`
- `session-search` → `core/src/tool/plugin/session-search.ts`
- `shell` → `core/src/tool/plugin/shell.ts`
- `skill` → `core/src/tool/plugin/skill.ts`
- `subagent` → `core/src/tool/plugin/subagent.ts`
- `todo` → `core/src/tool/plugin/todo.ts`
- `video-generate` → `core/src/tool/plugin/video-generate.ts`
- `webfetch` → `core/src/tool/plugin/webfetch.ts`
- `websearch` → `core/src/tool/plugin/websearch.ts`
- `write` → `core/src/tool/plugin/write.ts`

## Superficies pendientes de cierre en AflyxCode

1. CLI: subcomandos y flags exactos de la ayuda real, incluidos alias `sh`/`pwsh`, `upgrade --method`, `auth` con 6 subacciones, `mcp` con 4, `plugin` con 5, `debug` con 4, `session` con 4, `service` con 7, `stats` con 10 flags, `pair --url/--remote/--yes`, `serve --hostname/--port/--cors/--service/--stdio`.

2. TUI: 250 keybinds y 27 diálogos con comportamiento por teclas.

3. Servidor: 195 operaciones con semántica verificada, no solo ausencia de 5xx.

4. Tools: 28 tools con esquemas y efectos reales.

