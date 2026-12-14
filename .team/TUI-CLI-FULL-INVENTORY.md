# Inventario exhaustivo TUI/CLI de OpenCode 2.4.3 (desde el binario instalado)

> Fuente única: binario `opencode-243` instalado en Termux (ayudas reales ejecutadas + JS de su runtime embebido) y la nota del usuario `/storage/emulated/0/Nota d opencode, faltan.txt`. Sin repos clon. Fecha: 2026-12-13. El estado por elemento vive en `.team/MASTER-PARITY.md`.

## Resumen de conteos

- Subcomandos CLI: **18** (`upgrade, uninstall, acp, api, debug, auth, mcp, plugin, models, stats, mini, run, session, service, reload, machine, pair, serve`)
- Keybinds TUI: **250** acciones
- Órdenes slash observadas: **52**
- Diálogos J: **27**


## 1. Ayuda raíz literal

```text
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
```


## `upgrade --help` literal

```text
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
```


## `uninstall --help` literal

```text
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
```


## `acp --help` literal

```text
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
```


## `api --help` literal

```text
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
```


## `debug --help` literal

```text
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
```


## `auth --help` literal

```text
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
```


## `mcp --help` literal

```text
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
```


## `plugin --help` literal

```text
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
```


## `models --help` literal

```text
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
```


## `stats --help` literal

```text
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
```


## `mini --help` literal

```text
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
```


## `run --help` literal

```text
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
```


## `session --help` literal

```text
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
```


## `service --help` literal

```text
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
```


## `reload --help` literal

```text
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
```


## `machine --help` literal

```text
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
```


## `pair --help` literal

```text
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
```


## `serve --help` literal

```text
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


## 2. Keybinds completos (acción = teclas — descripción)

- `app.exit` = `"ctrl+c,ctrl+d,<leader>q"` — Exit the application
- `app.clear` = `"ctrl+l"` — Clear the screen in mini
- `app.debug` = `"none"` — Toggle debug panel
- `app.console` = `"none"` — Toggle console
- `app.scrap` = `"none"` — Open scrap screen
- `app.toggle.animations` = `"none"` — Toggle animations
- `app.toggle.file_context` = `"none"` — Toggle file context
- `app.toggle.diffwrap` = `"none"` — Toggle diff wrapping
- `app.toggle.paste_summary` = `"none"` — Toggle paste summary
- `command.palette.show` = `"ctrl+p"` — List available commands
- `help.show` = `"none"` — Open help dialog
- `docs.open` = `"none"` — Open documentation
- `opencode.settings` = `"none"` — Open settings
- `server.pair` = `"none"` — Pair device
- `service.restart` = `"none"` — Restart service
- `location.reload` = `"none"` — Reload configuration
- `diff.open` = `"none"` — Open diff viewer
- `diff.close` = `"escape,q"` — Close diff viewer
- `diff.down` = `"j,down"` — Move diff viewer down
- `diff.up` = `"k,up"` — Move diff viewer up
- `diff.page.down` = `"pagedown,ctrl+f"` — Page diff viewer down
- `diff.page.up` = `"pageup,ctrl+b"` — Page diff viewer up
- `diff.half_page.down` = `"ctrl+d"` — Scroll diff viewer down half a page
- `diff.half_page.up` = `"ctrl+u"` — Scroll diff viewer up half a page
- `diff.first` = `"gg,home"` — Go to the start of the diff
- `diff.last` = `"shift+g,end"` — Go to the end of the diff
- `diff.toggle` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.expand` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.expand_all` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.collapse` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.switch_focus` = `"none"` — Deprecated: keyboard navigation always controls the diff
- `diff.next_hunk` = `"]"` — Jump to next diff hunk
- `diff.previous_hunk` = `"["` — Jump to previous diff hunk
- `diff.next_file` = `"n,alt+down"` — Jump to next diff file
- `diff.previous_file` = `"p,alt+up"` — Jump to previous diff file
- `diff.toggle_file_tree` = `"b"` — Toggle diff viewer file tree
- `diff.single_patch` = `"s"` — Toggle single patch view
- `diff.switch_source` = `"d"` — Switch diff viewer source
- `diff.toggle_view` = `"v"` — Toggle diff viewer split or unified view
- `diff.toggle_fullscreen` = `"f"` — Toggle diff viewer full screen
- `diff.mark_reviewed` = `"m"` — Toggle selected diff file reviewed
- `diff.help` = `"?,shift+?,shift+/"` — Show more diff viewer shortcuts
- `prompt.editor` = `"<leader>e"` — Open external editor
- `theme.switch` = `"none"` — List available themes
- `theme.switch_mode` = `"none"` — Switch between light and dark theme mode
- `theme.mode.lock` = `"none"` — Lock or unlock theme mode
- `session.sidebar.toggle` = `"<leader>b"` — Toggle sidebar
- `pane.focus.left` = `"<leader>left"` — Focus session pane
- `pane.focus.right` = `"<leader>right"` — Focus right pane
- `terminal.select` = `"<leader>down"` — Select terminal
- `terminal.toggle` = `"<leader>t"` — Toggle terminal pane
- `terminal.close` = `"<leader>up"` — Close terminal pane
- `session.toggle.scrollbar` = `"none"` — Toggle session scrollbar
- `opencode.status` = `"<leader>s"` — View status
- `opencode.debug` = `"none"` — View debug info
- `session.export` = `"<leader>x"` — Export session to editor
- `session.copy` = `"none"` — Copy session transcript
- `session.copy.id` = `"none"` — Copy session ID
- `session.move` = `"none"` — Manage workspaces
- `session.new` = `"<leader>n"` — Create a new session
- `session.list` = `"<leader>l"` — List all sessions
- `open.menu` = `"ctrl+o"` — Open recent sessions and projects
- `session.tab.next` = `"ctrl+tab,alt+down"` — Switch to next open session tab
- `session.tab.previous` = `"ctrl+shift+tab,alt+up"` — Switch to previous open session tab
- `session.tab.history.back` = `"none"` — Go back in session tab history
- `session.tab.history.forward` = `"ctrl+i"` — Go forward in session tab history
- `session.tab.next_unread` = `"alt+shift+down"` — Switch to next unread session tab
- `session.tab.previous_unread` = `"alt+shift+up"` — Switch to previous unread session tab
- `session.tab.close` = `"<leader>w"` — Close current session tab
- `session.tab.reopen` = `"ctrl+shift+t"` — Reopen last closed session tab
- `session.timeline` = `"<leader>g"` — Show session timeline
- `session.find` = `"<leader>f,super+f"` — Find in session
- `session.fork` = `"none"` — Fork session from message
- `session.rename` = `"ctrl+r"` — Rename session
- `session.delete` = `"ctrl+d"` — Delete session
- `session.share` = `"none"` — Deprecated: session sharing was removed
- `session.unshare` = `"none"` — Deprecated: session sharing was removed
- `session.interrupt` = `"escape"` — Interrupt current session
- `session.background` = `"ctrl+b"` — Background blocking session tools
- `session.compact` = `"<leader>c"` — Compact the session
- `session.aside` = `"none"` — Ask a side question
- `session.cd` = `"none"` — Change working directory
- `session.queued_prompts` = `"<leader>q"` — Manage queued prompts
- `queued_prompt.undo` = `"ctrl+u"` — Undo queued prompt
- `queued_prompt.delete` = `"ctrl+d"` — Delete queued prompt
- `session.toggle.exploration_grouping` = `"none"` — Toggle related tool call grouping
- `session.verbosity.cycle` = `"none"` — Cycle transcript verbosity
- `session.child.first` = `"down"` — Toggle subagent picker
- `session.child.next` = `"right"` — Go to next child session
- `session.child.previous` = `"left"` — Go to previous child session
- `session.parent` = `"up"` — Go to parent session
- `session.pin.toggle` = `"ctrl+f"` — Pin or unpin session in the session list
- `session.quick_switch.1` = `"<leader>1"` — Switch to session in quick slot 1
- `session.quick_switch.2` = `"<leader>2"` — Switch to session in quick slot 2
- `session.quick_switch.3` = `"<leader>3"` — Switch to session in quick slot 3
- `session.quick_switch.4` = `"<leader>4"` — Switch to session in quick slot 4
- `session.quick_switch.5` = `"<leader>5"` — Switch to session in quick slot 5
- `session.quick_switch.6` = `"<leader>6"` — Switch to session in quick slot 6
- `session.quick_switch.7` = `"<leader>7"` — Switch to session in quick slot 7
- `session.quick_switch.8` = `"<leader>8"` — Switch to session in quick slot 8
- `session.quick_switch.9` = `"<leader>9"` — Switch to session in quick slot 9
- `session.tab.select.1` = `"<leader>1,ctrl+1"` — Switch to session tab 1
- `session.tab.select.2` = `"<leader>2,ctrl+2"` — Switch to session tab 2
- `session.tab.select.3` = `"<leader>3,ctrl+3"` — Switch to session tab 3
- `session.tab.select.4` = `"<leader>4,ctrl+4"` — Switch to session tab 4
- `session.tab.select.5` = `"<leader>5,ctrl+5"` — Switch to session tab 5
- `session.tab.select.6` = `"<leader>6,ctrl+6"` — Switch to session tab 6
- `session.tab.select.7` = `"<leader>7,ctrl+7"` — Switch to session tab 7
- `session.tab.select.8` = `"<leader>8,ctrl+8"` — Switch to session tab 8
- `session.tab.select.9` = `"<leader>9,ctrl+9"` — Switch to session tab 9
- `session.tab.select.10` = `"<leader>0,ctrl+0"` — Switch to session tab 10
- `stash.delete` = `"ctrl+d"` — Delete stash entry
- `model.dialog.provider` = `"ctrl+a"` — Open provider list from model dialog
- `model.dialog.favorite` = `"ctrl+f"` — Toggle model favorite status
- `model.dialog.usage` = `"ctrl+u"` — Open usage limits from model dialog
- `model.list` = `"<leader>m"` — List available models
- `model.cycle_recent` = `"f2"` — Next recently used model
- `model.cycle_recent_reverse` = `"shift+f2"` — Previous recently used model
- `model.cycle_favorite` = `"none"` — Next favorite model
- `model.cycle_favorite_reverse` = `"none"` — Previous favorite model
- `mcp.list` = `"none"` — List MCP servers
- `usage.show` = `"none"` — View usage limits
- `provider.connect` = `"none"` — Connect integration
- `agent.list` = `"<leader>a"` — List agents
- `agent.cycle` = `"shift+tab"` — Next agent
- `agent.cycle.reverse` = `"none"` — Previous agent
- `variant.cycle` = `"ctrl+t"` — Cycle model variants
- `variant.list` = `"none"` — List model variants
- `speed.cycle` = `"none"` — Cycle model speeds
- `speed.list` = `"none"` — List model speeds
- `session.page.up` = `"pageup,ctrl+alt+b,kppageup"` — Scroll messages up by one page
- `session.page.down` = `"pagedown,ctrl+alt+f,kppagedown"` — Scroll messages down by one page
- `session.line.up` = `"ctrl+alt+y"` — Scroll messages up by one line
- `session.line.down` = `"ctrl+alt+e"` — Scroll messages down by one line
- `session.half.page.up` = `"ctrl+alt+u"` — Scroll messages up by half page
- `session.half.page.down` = `"ctrl+alt+d"` — Scroll messages down by half page
- `session.first` = `"ctrl+g,home,alt+home,kphome"` — Navigate to first message
- `session.last` = `"ctrl+alt+g,end,kpend"` — Navigate to last message
- `session.message.next` = `"none"` — Navigate to next message
- `session.message.previous` = `"none"` — Navigate to previous message
- `session.message.user.next` = `"none"` — Navigate to next user message
- `session.message.user.previous` = `"none"` — Navigate to previous user message
- `session.messages_last_user` = `"alt+end"` — Navigate to last user message
- `messages.copy` = `"<leader>y"` — Copy message
- `session.undo` = `"<leader>u"` — Undo message
- `session.redo` = `"<leader>r"` — Redo message
- `session.toggle.thinking` = `"none"` — Toggle thinking blocks visibility
- `prompt.submit` = `"none"` — Submit prompt
- `prompt.queue` = `"<leader>return"` — Queue prompt
- `prompt.editor_context.clear` = `"none"` — Clear editor context
- `prompt.images.view` = `"<leader>i"` — View image attachments
- `prompt.skills` = `"none"` — Open skill selector
- `prompt.stash` = `"none"` — Stash prompt
- `prompt.stash.pop` = `"none"` — Pop stashed prompt
- `prompt.stash.list` = `"none"` — List stashed prompts
- `prompt.clear` = `"ctrl+c"` — Clear input field
- `prompt.paste` = `{ key: "ctrl+v", preventDefault: false }` — Paste from clipboard
- `input.submit` = `"return"` — Submit input
- `input.newline` = `"shift+return,ctrl+return,alt+return,ctrl+j"` — Insert newline in input
- `input.move.left` = `"left,ctrl+b"` — Move cursor left in input
- `input.move.right` = `"right,ctrl+f"` — Move cursor right in input
- `input.move.up` = `"up"` — Move cursor up in input
- `input.move.down` = `"down"` — Move cursor down in input
- `input.select.left` = `"shift+left"` — Select left in input
- `input.select.right` = `"shift+right"` — Select right in input
- `input.select.up` = `"shift+up"` — Select up in input
- `input.select.down` = `"shift+down"` — Select down in input
- `input.line.home` = `"ctrl+a"` — Move to start of line in input
- `input.line.end` = `"ctrl+e"` — Move to end of line in input
- `input.select.line.home` = `"ctrl+shift+a"` — Select to start of line in input
- `input.select.line.end` = `"ctrl+shift+e"` — Select to end of line in input
- `input.visual.line.home` = `"alt+a"` — Move to start of visual line in input
- `input.visual.line.end` = `"alt+e"` — Move to end of visual line in input
- `input.select.visual.line.home` = `"alt+shift+a"` — Select to start of visual line in input
- `input.select.visual.line.end` = `"alt+shift+e"` — Select to end of visual line in input
- `input.buffer.home` = `"none"` — Move to start of buffer in input
- `input.buffer.end` = `"none"` — Move to end of buffer in input
- `input.select.buffer.home` = `"shift+home"` — Select to start of buffer in input
- `input.select.buffer.end` = `"shift+end"` — Select to end of buffer in input
- `input.delete.line` = `"ctrl+shift+d"` — Delete line in input
- `input.delete.to.line.end` = `"ctrl+k"` — Delete to end of line in input
- `input.delete.to.line.start` = `"ctrl+u"` — Delete to start of line in input
- `input.backspace` = `"backspace,shift+backspace"` — Backspace in input
- `input.delete` = `"ctrl+d,delete,shift+delete"` — Delete character in input
- `input.undo` = `"ctrl+-,super+z"` — Undo in input
- `input.redo` = `"ctrl+.,super+shift+z"` — Redo in input
- `input.word.forward` = `"alt+f,alt+right,ctrl+right"` — Move word forward in input
- `input.word.backward` = `"alt+b,alt+left,ctrl+left"` — Move word backward in input
- `input.select.word.forward` = `"alt+shift+f,alt+shift+right"` — Select word forward in input
- `input.select.word.backward` = `"alt+shift+b,alt+shift+left"` — Select word backward in input
- `input.delete.word.forward` = `"alt+d,alt+delete,ctrl+delete"` — Delete word forward in input
- `input.delete.word.backward` = `"ctrl+w,ctrl+backspace,alt+backspace"` — Delete word backward in input
- `input.select.all` = `"super+a"` — Select all in input
- `prompt.history.previous` = `"up"` — Previous history item
- `prompt.history.next` = `"down"` — Next history item
- `composer.subagent.up` = `"up"` — Previous subagent
- `composer.subagent.down` = `"down"` — Next subagent
- `composer.subagent.select` = `"return"` — Navigate to subagent
- `composer.subagent.interrupt` = `"ctrl+d"` — Interrupt subagent
- `composer.shell.up` = `"up"` — Previous shell
- `composer.shell.down` = `"down"` — Next shell
- `composer.shell.select` = `"return"` — View shell output
- `composer.shell.kill` = `"ctrl+d"` — Kill shell command
- `composer.script.up` = `"up"` — Previous script
- `composer.script.down` = `"down"` — Next script
- `composer.script.cancel` = `"ctrl+d"` — Cancel script
- `composer.terminal.up` = `"up,k"` — Previous terminal
- `composer.terminal.down` = `"down,j"` — Next terminal
- `composer.terminal.select` = `"return"` — Select terminal
- `dialog.select.prev` = `"up,ctrl+p"` — Move to previous dialog item
- `dialog.select.next` = `"down,ctrl+n"` — Move to next dialog item
- `dialog.select.page_up` = `"pageup"` — Move up one page in dialog
- `dialog.select.page_down` = `"pagedown"` — Move down one page in dialog
- `dialog.select.home` = `"home"` — Move to first dialog item
- `dialog.select.end` = `"end"` — Move to last dialog item
- `dialog.select.submit` = `"return"` — Submit selected dialog item
- `dialog.prompt.submit` = `"return"` — Submit dialog prompt
- `dialog.integration.rename` = `"ctrl+r"` — Rename integration account
- `dialog.integration.delete` = `"ctrl+d"` — Delete integration account
- `dialog.integration.copy` = `"tab"` — Copy authorization link
- `dialog.worktree.generate` = `"tab"` — Generate worktree name
- `dialog.move_session.new` = `"ctrl+a"` — New worktree
- `dialog.move_session.move` = `"ctrl+m"` — Move session to worktree
- `dialog.move_session.delete` = `"ctrl+d"` — Delete worktree
- `dialog.move_session.refresh` = `"ctrl+r"` — Refresh worktrees
- `prompt.autocomplete.prev` = `"up,ctrl+p"` — Move to previous autocomplete item
- `prompt.autocomplete.next` = `"down,ctrl+n"` — Move to next autocomplete item
- `prompt.autocomplete.hide` = `"escape"` — Hide autocomplete
- `prompt.autocomplete.select` = `"return"` — Select autocomplete item
- `prompt.autocomplete.complete` = `"tab"` — Complete autocomplete item
- `permission.prompt.fullscreen` = `"ctrl+f"` — Toggle permission prompt fullscreen
- `plugins.toggle` = `"return"` — Toggle plugin
- `dialog.mcp.toggle` = `"space"` — Toggle MCP server
- `dialog.plugins.error` = `"space"` — View plugin error
- `dialog.plugins.update` = `"ctrl+u"` — Update plugin from plugin dialog
- `dialog.plugins.check` = `"ctrl+r"` — Check for plugin updates from plugin dialog
- `terminal.suspend` = `"ctrl+z"` — Suspend terminal
- `terminal.title.toggle` = `"none"` — Toggle terminal title
- `plugins.list` = `"none"` — Open plugin manager dialog
- `which-key.toggle` = `"ctrl+alt+k"` — Toggle which-key panel
- `which-key.layout.toggle` = `"ctrl+alt+shift+k"` — Switch which-key layout
- `which-key.pending.toggle` = `"ctrl+alt+shift+p"` — Toggle which-key pending preview
- `which-key.group.previous` = `"ctrl+alt+left,ctrl+alt+["` — Previous which-key group
- `which-key.group.next` = `"ctrl+alt+right,ctrl+alt+]"` — Next which-key group
- `which-key.scroll.up` = `"ctrl+alt+up,ctrl+alt+p"` — Scroll which-key up
- `which-key.scroll.down` = `"ctrl+alt+down,ctrl+alt+n"` — Scroll which-key down
- `which-key.page.up` = `"ctrl+alt+pageup"` — Page which-key up
- `which-key.page.down` = `"ctrl+alt+pagedown"` — Page which-key down
- `which-key.home` = `"ctrl+alt+home"` — Jump to first which-key binding
- `which-key.end` = `"ctrl+alt+end"` — Jump to last which-key binding

## 3. Órdenes slash (nota del usuario, orden de aparición)

1. `/agents`
2. `/audit`
3. `/btw`
4. `/cd`
5. `/clear`
6. `/compact`
7. `/connect`
8. `/continue`
9. `/copy`
10. `/debug`
11. `/diff`
12. `/editor`
13. `/effort`
14. `/exit`
15. `/export`
16. `/fork`
17. `/help`
18. `/init`
19. `/mcps`
20. `/models`
21. `/new`
22. `/ocr-health`
23. `/ocr-review`
24. `/open`
25. `/pair`
26. `/plugins`
27. `/project`
28. `/projects`
29. `/q`
30. `/quit`
31. `/reload`
32. `/rename`
33. `/resume`
34. `/review`
35. `/rust-anything:port_unit`
36. `/rust-anything:port_whole_app`
37. `/sessions`
38. `/settings`
39. `/skills`
40. `/spec`
41. `/stats`
42. `/status`
43. `/team`
44. `/terminal`
45. `/themes`
46. `/thinking`
47. `/timeline`
48. `/undo`
49. `/update`
50. `/variants`
51. `/web`
52. `/worktrees`

## 4. Diálogos (J1–J27 del mapa maestro)

- `J1` Command palette — `command-palette.tsx`
- `J2` Agente — `dialog-agent.tsx`
- `J3` Configuración — `dialog-config.tsx`
- `J4` Debug — `dialog-debug.tsx`
- `J5` Detalles de error — `dialog-error-details.tsx`
- `J6` Experimentos — `dialog-experiments.tsx`
- `J7` Upsell Go — `dialog-go-upsell.tsx`
- `J8` Highlights — `dialog-highlights.tsx`
- `J9` Previsualización de imagen — `dialog-image-preview.tsx`
- `J10` Integración — `dialog-integration.tsx`
- `J11` MCP — `dialog-mcp.tsx`
- `J12` Modelo gratuito — `dialog-model-free.tsx`
- `J13` Modelo — `dialog-model.tsx`
- `J14` Abrir — `dialog-open.tsx`
- `J15` Pairing — `dialog-pair.tsx`
- `J16` Lista de sesiones — `dialog-session-list.tsx`
- `J17` Renombrar sesión — `dialog-session-rename.tsx`
- `J18` Salida de shell — `dialog-shell-output.tsx`
- `J19` Skill — `dialog-skill.tsx`
- `J20` Velocidad — `dialog-speed.tsx`
- `J21` Stash de prompt — `dialog-stash.tsx`
- `J22` Status — `dialog-status.tsx`
- `J23` Lista de temas — `dialog-theme-list.tsx`
- `J24` Actualización — `dialog-update.tsx`
- `J25` Variante de modelo — `dialog-variant.tsx`
- `J26` Cambios de archivo del workspace — `dialog-workspace-file-changes.tsx`
- `J27` Workspaces / worktree — `dialog-workspaces.tsx`

## 5. Chat: partes y estados (reducer del runtime embebido)

- `session.inbox.enqueued/delivered/cancelled`: cola de prompts con `inboxID`.
- `session.step.started`: etiqueta de agente + estado running.
- Texto: fragmentos por `(assistantMessageID, "text", ordinal)` con `session.text.delta/ended`.
- Razonamiento: `session.reasoning.delta/ended` → bloque `Thinking: {texto}` solo si thinking visible.
- Herramientas: `session.tool.input.started` (streaming) → `session.tool.input.delta/ended` → `session.tool.called` (running, input, executed/native, tiempos).
- Adjuntos de mención: file/agent/skill con deduplicación por URL; chips virtuales `@valor`.

## 6. Prompt `/` y `@` (funciones del runtime: `Ge`, `XM`, `UM`, `ct`, `he`/`Me`)

- Popup con modos `reference`, `command`, `directory`.
- `@`: agentes no primarios/no ocultos + archivos del buscador (rango `#start-end`) + referencias configuradas.
- Directorio + Tab = entrar; directorio + Return = insertar mención.
- Return en slash ejecuta si no lleva argumentos; Tab completa sin ejecutar; Esc oculta; Ctrl+C limpia el disparador en modo comando.

## 7. Superficies restantes inventariadas en el binario

- Sidebar de sesión (estado, tokens, coste, eventos) — presente en nuestro `tui/sidebar.rs`.
- Terminal PTY persistente (new/next/replay/export) — presente.
- Temas (lista/selección/transición) — presente vía `settings`.
- Barra de estado y devtools (tokens/coste/eventos) — presente.
- Superficie de servidor: 195 operaciones del contrato (ver `contracts/compat-2.4.3.json`).


## 8. Literales internos del runtime (extracción exhaustiva 2026-12-13)

### 8.1 Eventos de sesión/chat (65 literales `session.*`)

- `session.created.client`
- `session.created.server`
- `session.error`
- `session.created`
- `session.message.content.updated`
- `session.deleted`
- `session.forked`
- `session.inbox.delivered`
- `session.inbox.enqueued`
- `session.inbox.cancelled`
- `session.inbox.delivery.changed`
- `session.step.started`
- `session.step.first`
- `session.step.streamed`
- `session.step.ended`
- `session.step.failed`
- `session.text.started`
- `session.text.ended`
- `session.tool.input.started`
- `session.tool.input.ended`
- `session.tool.called`
- `session.tool.success`
- `session.tool.failed`
- `session.reasoning.started`
- `session.reasoning.ended`
- `session.compaction.started`
- `session.compaction.ended`
- `session.compaction.failed`
- `session.revert.staged`
- `session.revert.cleared`
- `session.revert.committed`
- `session.text.delta`
- `session.reasoning.delta`
- `session.tool.input.delta`
- `session.tool.progress`
- `session.message`
- `session.compaction.delta`
- `session.messages`
- `session.message.list`
- `session.fork`
- `session.switch`
- `session.compact`
- `session.revert.stage`
- `session.revert.clear`
- `session.revert.commit`
- `session.diff`
- `session.inbox.list`
- `session.message.list.`
- `session.inbox.cancel`
- `session.inbox.update`
- `session.message.get`
- `session.updated`
- `session.status`
- `session.idle`
- `session.share`
- `session.message.next`
- `session.message.previous`
- `session.message.user.next`
- `session.message.user.previous`
- `session.revert`
- `session.inbox`
- `session.message.sync`
- `session.message.restore`
- `session.message.more`
- `session.message.load`

### 8.2 Variables de entorno `OPENCODE_*` (59 únicas)

- `OPENCODE_GITLAB_AUTH_CLIENT_ID`
- `OPENCODE_TOOL_GUIDANCE`
- `OPENCODE_PTY_BIN2`
- `OPENCODE_REPO_CLONE_GITHUB_BASE_URL`
- `OPENCODE_WORKTREE_BASE`
- `OPENCODE_WORKTREE_PATH`
- `OPENCODE_TERMINAL`
- `OPENCODE_FLAGS`
- `OPENCODE_DISABLE_GZIP`
- `OPENCODE_DISABLE_FREE_MODELS`
- `OPENCODE_CONFIG_CONTENT`
- `OPENCODE_CONFIG_DIR`
- `OPENCODE_DB`
- `OPENCODE_DISABLE_CHANNEL_DB`
- `OPENCODE_DRIVE`
- `OPENCODE_ZED_DB`
- `OPENCODE_PASSWORD`
- `OPENCODE_SERVER_PASSWORD`
- `OPENCODE_PRINT_LOGS`
- `OPENCODE_PTY_HANDOFF5`
- `OPENCODE_PTY_SOCKET_DIR`
- `OPENCODE_SSH_ASKPASS_PORT`
- `OPENCODE_CLIENT`
- `OPENCODE_LOG_LEVEL`
- `OPENCODE_CLI_CONFIG_CONTENT`
- `OPENCODE_DISABLE_AUTOUPDATE`
- `OPENCODE_RELEASE_HIGHLIGHTS`
- `OPENCODE_TEST_HOME`
- `OPENCODE_FILEWATCHER_DISABLE`
- `OPENCODE_DISABLE_FILEWATCHER`
- `OPENCODE_PHOTON_WASM_PATH`
- `OPENCODE_CLAUDE_PATH`
- `OPENCODE_BROWSER_ALLOW_PRIVATE_LAN`
- `OPENCODE_SESSION_ID`
- `OPENCODE_API_KEY`
- `OPENCODE_SIMULATE`
- `OPENCODE_MODELS_URL`
- `OPENCODE_MODELS_PATH`
- `OPENCODE_DISABLE_MODELS_FETCH`
- `OPENCODE_CONFIG_PROJECT_DISABLE`
- `OPENCODE_DISABLE_PROJECT_CONFIG`
- `OPENCODE_DISABLE_CLAUDE_CODE`
- `OPENCODE_DISABLE_CLAUDE_CODE_SKILLS`
- `OPENCODE_CONFIG`
- `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT`
- `OPENCODE_GIT_BASH_PATH`
- `OPENCODE_DISABLE_FFF`
- `OPENCODE_SHOW_TTFD`
- `OPENCODE_DIRECT_TRACE`
- `OPENCODE_SSH_ASKPASS_TOKEN`
- `OPENCODE_STORY`
- `OPENCODE_DRIVE_RENDERER`
- `OPENCODE_EDITOR_SSE_PORT`
- `OPENCODE_ROUTE`
- `OPENCODE_TUI_CHANNEL`
- `OPENCODE_FAST_BOOT`
- `OPENCODE_PTY_HANDOFF`
- `OPENCODE_PTY_BIN`
- `OPENCODE_PTY_SOCKET_DIROPENCODE_PTY_SOCKET_DIR`

### 8.3 Pares nombre+descripción en el bundle (42)

Son sobre todo nombres de tools registradas y comandos dinámicos; los 28 tools nativos están en `core` del rival y en nuestro mapa C.

- `open_terminal`
- `write_terminal`
- `machine`
- `list`
- `copy`
- `move`
- `forward`
- `unforward`
- `opencode`
- `rename`
- `worktree_create`
- `worktree_list`
- `worktree_remove`
- `models`
- `artifact_read`
- `artifact_update`
- `artifact_delete`
- `automation`
- `create`
- `pause`
- `resume`
- `delete`
- `interrupt`
- `browser`
- `init`
- `review`
- `goal`
- `watch`
- `unwatch`
- `watches`
- `events`
- `comet`
- `orbit`
- `duet`
- `scan`
- `weave`
- `tide`
- `shuttle`
- `bridge`
- `squeeze`
- `image_generation`
- `web_search`

### 8.4 Límite honesto de la extracción

Los nombres de componentes/funciones están ofuscados en el bundle (identificadores renombrados). La evidencia conductual estable son los literales: ayudas `--help`, keybinds con descripción, eventos `session.*`, env vars, descripciones de comandos slash (nota del usuario) y mensajes de error. Todo elemento del mapa debe poder trazarse a uno de esos literales o a una ayuda ejecutada del binario.

### 8.5 Equivalencias AflyxCode de esta tanda

- Eventos `session.tool.*` → sink `Progress::Tool` + SSE `tool` + bloques `tool` en la TUI.
- `session.reasoning.*` → bloques `Thinking:` solo con thinking visible (`/thinking`).
- `session.inbox.*` → cola de prompts (`leader+q`, fases).
- `session.compaction.*` → `/compact` con estado en `SessionPhases`.
- `session.revert.*` → `/undo`/`/rewind`/`/redo` con checkpoints.
- `OPENCODE_*` → nuestras `AFLYX_*` por entorno del despliegue (mismos conceptos, sin nombres del rival en el producto).

## 9. Terceros en CLI/TUI (literales del binario, conteos de ocurrencias)

Método: conteo de subcadenas en el binario completo. Confianza alta si el término aparece en el chunk JS de la TUI/CLI (región ≈127–191 MB) y el conteo es alto; baja si solo aparece en diccionarios de empaquetado.

| Pieza rival | Ocurrencias | Para qué | Equivalente AflyxCode (Rust) |
|---|---:|---|---|
| `@opentui` + `solid-js` | 1529 / 10 (+`solid` 91) | Framework de TUI y reactividad | ratatui + crossterm (propio) |
| `@ai-sdk/*` | 12280 | SDKs de proveedores IA | reqwest + protocolos propios (OpenAI/Anthropic/Gemini/tool calls) |
| `effect` | 3575 | Runtime funcional (servicios, errores, streams) | tokio + tipos propios |
| `iroh` | 9735 | P2P/QUIC entre máquinas | crate `iroh` (Rust) cuando toque; hoy TCP/HTTP local |
| `bun` + `node:` | 16090 / 912 | Runtime JS embebido | nativo Rust (sin runtime JS) |
| `tree-sitter` / `web-tree-sitter` | 294 / 6 | Parsing y resaltado | repo map nativo Rust (símbolos/referencias) |
| `photon` | 182 | Imagen (decodificar/escalar) | crate `image` + ratatui-image |
| `fuzzysort` | 3 (débil) | Búsqueda difusa de archivos | `prompt::fuzzy_score` propio |
| `minimatch`/`micromatch` | 63 / 1 | Glob | `glob_files` propio |
| `marked` | 60 | Markdown→HTML | render propio (strip/markdown básico) |
| `zod` | 811 | Validación de esquemas | serde + validación propia |
| `hono` | 78 | Servidor HTTP del rival | axum |
| `drizzle` + `sqlite` | 55 / 242 | ORM + SQLite | rusqlite directo |
| `websocket`/`ws`/`undici`/`eventsource` | 432 / 5824 / 29 / 2 | Transporte en vivo | SSE + WS crudo propio (dashboard) |
| `clipboard` + `osc52` | 1490 / 12 | Copiar al portapapeles | herramientas del sistema (termux-clipboard-set et al.) |
| `modelcontextprotocol` | 70 | MCP | `rmcp` |
| `oauth`/`pkce`/`jose` | 395 / 2 / 12 | Auth de proveedores/MCP | flujo propio PKCE S256 (`mcp_auth`) sin crate JWT |
| `ghostty`/`xterm` | 19 / 28 (débil) | Terminal embebida alterna | `portable-pty` (PTY real) |
| `sentry`/`telemetry`/`analytics` | 11 / 113 / 5 (débil) | Telemetría del rival | **no incluimos telemetría** (decisión de producto) |
| `paddle`/`stripe`/`billing` | 9 / 5 / 11 (débil) | Cobro del rival | QvaPay propio (ver spec de monetización, aparcado) |

### Proveedores externos más citados en el binario (hosts, top)

`openrouter.ai`, `ai-gateway.vercel.sh`, `api.llmgateway.io`, `nano-gpt.com`, `api.kilo.ai`, `github.com`, `opencode.ai`, `api.venice.ai`, `api.edenai.run`, `router.huggingface.co`, `inference.do-ai.run`, `api-gateway.merge.dev`, `api.cloudflare.com`, `dashscope.aliyuncs.com`, `router.requesty.ai`, `api.concentrate.ai`, `api.novita.ai`, `aihubmix.com`, `api.ofox.ai`, `api.aimlapi.com`, `api.poe.com`, `api.openai.com`, `api.302.ai`, `api.fireworks.ai`, `generativelanguage.googleapis.com`, `zenmux.ai`.

Nuestro catálogo (`settings_catalog::all()`) debe cubrir al menos los protocolos (OpenAI-compatible sirve para la mayoría de gateways) y añadir presets por host cuando se pidan; `api_key_env` por proveedor, nunca secretos embebidos.

### 9.1 Lo propio que debe cuidarse (no copiar)

- Sin telemetría ni analytics: decisión de producto; el rival los menciona débilmente y no los emulamos.
- Sin runtime JS: todo Rust nativo; los plugins JS de terceros no se ejecutan (MCP y skills declarativas sí).
- Termux primero: PTY, rutas y sandbox con degradación explícita en Android.

## 10. Extracción profunda del runtime (2026-12-13, sin cargo)

### 10.1 Imports con scope en el bundle

`@radix-ui/react-{label,slot,select}`, `@/components/ui/{card,button,input,label,select,textarea}`, `@aws-sdk/signature-v4-crt` — son de la superficie **web** embebida, no de la TUI de terminal. Conclusión: la web del rival usa React+Radix; nuestro dashboard es HTML propio sin framework (decisión: no portar React).

### 10.2 Eventos por dominio (literales `dominio.accion`)

- `session.*`: 89 · `prompt.*`: 10 · `dialog.*`: 12 · `mcp.*`: 8 · `config.*`: 5 · `agent.*`: 2 · `server.*`: 2 · `model.*`: 2 · `plugin.*`: 1 · `terminal.*`: 1.
- La lista completa de `session.*` está en §8.1; `prompt.*` son los del composer (`prompt.autocomplete.*`, `prompt.submit`, `prompt.queue`, `prompt.stash`, `prompt.clear`, `prompt.paste`, `prompt.history.*`, `prompt.editor`, `prompt.images.view`, `prompt.skills`, `prompt.editor_context.clear`).

### 10.3 Temas

Literales de tema detectados: familia `nord` (nord0–nord15), `catppuccin-frappe`, `catppuccin-macchiato`, `one-dark`. Nuestros temas viven en `settings::list_themes()`; añadir nord/catppuccin/one-dark como temas propios es trabajo pendiente (M5/temas).

### 10.4 Lenguajes con presencia alta en el binario

`go` (9232, en gran parte el runtime Go embebido), `rust` (3355), `cpp` (1238), `zig` (1827), `markdown` (1995), `json` (3194), `lua` (734), `typescript` (268), `java` (243), `yaml` (171), `bash` (173). No son conteos de soporte LSP: son ocurrencias de texto en todo el binario. El soporte LSP real se declara por servidor en config, no por estos conteos.

### 10.5 Hosts externos únicos: 669

El top está en §9. La mayoría son gateways de IA del catálogo de proveedores. Nuestro protocolo OpenAI-compatible cubre la clase completa; los presets por host viven en `settings_catalog`.

## 11. Tercera pasada profunda (2026-12-14)

- **Analytics**: 0 llamadas `track("...")` en el binario; la telemetría del rival no usa ese patrón en este chunk. Decisión propia: sin telemetría.
- **Servidores LSP por nombre**: `pyright` 81 ocurrencias (menciones en código), `typescript-language-server` 3, `rust-analyzer` 1, `clangd` 1, `zls` 1; `gopls`, `lua-language-server`, `intelephense`, `jdtls`, `kotlin-language-server`, `terraform-ls`, `yaml/bash-language-server` 0. Conclusión: los LSP se configuran por usuario/proyecto, no vienen cableados por nombre en la TUI. Nuestro `lsp.rs` sigue el mismo modelo (configurable).
- **Temas por nombre**: `opencode`, `opencode-classic`, `catppuccin-frappe`, `catppuccin-macchiato` y la paleta `nord0..nord15`. Pendiente nuestro: añadir temas `opencode`, `opencode-classic`, `catppuccin-frappe`, `catppuccin-macchiato`, `nord` como archivos de tema propios.
- **Descripciones de comandos**: el chunk de comandos slash usa registros con `name`/`description`/`slash` separados; la lista completa observable sigue siendo la de la nota del usuario (52) más los builtins del runtime (`editor`, `settings`, `new`, `compact`, `exit/quit`).

### Pendiente derivado de esta pasada

1. Temas con nombre propio del rival (`opencode`, `opencode-classic`, `catppuccin-*`, `nord`) en `settings::list_themes()`.
2. Nada más que extraer de literales: el resto de la paridad es semántica (195 ops) y comportamiento de la TUI ya cableado.

## 12. Sonda de API real (2026-12-14, binario instalado)

`opencode-243 serve` con `OPENCODE_SERVER_PASSWORD` responde en `/api/*` con Basic auth de usuario `opencode` (sin auth: `{"_tag":"UnauthorizedError"}`). Formas verificadas en vivo:

- `GET /api/global/health` → 200 con auth.
- `GET /api/session` → `{"data":[],"cursor":{"previous":null,"next":null}}` — misma forma `data`+`cursor` que implementa AflyxCode.

El diferencial automatizado vive en `tests/differential_real.rs` (`api_real_coincide_en_forma_con_aflyx`, compara claves de `/api/session|config|provider|agent`); se ejecuta donde exista el binario del rival y se omite con mensaje explícito en CI.
