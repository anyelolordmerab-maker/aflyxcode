import * as vscode from 'vscode';

let secretStore: vscode.SecretStorage;
function settings() {
  const c = vscode.workspace.getConfiguration('aflyx');
  return { base: (c.get<string>('serverUrl') || 'http://127.0.0.1:8787').replace(/\/$/, '') };
}
function validateServerUrl(raw: string) {
  const u = new URL(raw);
  const loopback = ['127.0.0.1', 'localhost', '[::1]'].includes(u.hostname);
  if (u.protocol !== 'https:' && !(u.protocol === 'http:' && loopback)) {
    throw new Error('AflyxCode requires HTTPS for remote servers; plain HTTP is allowed only on loopback.');
  }
  if (u.username || u.password || u.search || u.hash) throw new Error('Server URL cannot embed credentials, query parameters or fragments.');
  return u;
}
async function api(path: string, init: RequestInit = {}) {
  const s = settings();
  validateServerUrl(s.base);
  const headers = new Headers(init.headers);
  headers.set('Content-Type', 'application/json');
  const token = await secretStore.get('aflyx.apiToken');
  if (token) headers.set('Authorization', `Bearer ${token}`);
  const r = await fetch(`${s.base}${path}`, { ...init, headers, redirect: 'error' });
  if (!r.ok) throw new Error(`AflyxCode HTTP ${r.status}: ${await r.text()}`);
  return r.json();
}

class AflyxFileItem extends vscode.TreeItem {
  constructor(public readonly filePath: string, public readonly directory: boolean) {
    super(filePath.split('/').pop() || filePath, directory ? vscode.TreeItemCollapsibleState.Collapsed : vscode.TreeItemCollapsibleState.None);
    this.contextValue = directory ? 'directory' : 'file';
    this.iconPath = new vscode.ThemeIcon(directory ? 'folder' : 'file');
    if (!directory) this.command = { command: 'aflyx.openWorkspaceFile', title: 'Open file', arguments: [filePath] };
  }
}
class AflyxWorkspaceProvider implements vscode.TreeDataProvider<AflyxFileItem> {
  private changed = new vscode.EventEmitter<AflyxFileItem | undefined>();
  readonly onDidChangeTreeData = this.changed.event;
  refresh() { this.changed.fire(undefined); }
  getTreeItem(item: AflyxFileItem) { return item; }
  async getChildren(item?: AflyxFileItem): Promise<AflyxFileItem[]> {
    const path = item?.filePath || '';
    const data = await api(`/v1/workspace/files?path=${encodeURIComponent(path)}`) as { files: Array<{path:string;is_dir:boolean}> };
    return data.files.map(f => new AflyxFileItem(f.path, f.is_dir));
  }
}

export function activate(context: vscode.ExtensionContext) {
  secretStore = context.secrets;
  context.subscriptions.push(vscode.commands.registerCommand('aflyx.setApiToken', async () => {
    const value = await vscode.window.showInputBox({ prompt: 'AflyxCode API token', password: true, ignoreFocusOut: true });
    if (value === undefined) return;
    if (value.length < 32) { vscode.window.showErrorMessage('Token must contain at least 32 characters.'); return; }
    await secretStore.store('aflyx.apiToken', value);
    vscode.window.showInformationMessage('AflyxCode API token stored in VS Code SecretStorage.');
  }));
  context.subscriptions.push(vscode.commands.registerCommand('aflyx.clearApiToken', async () => {
    await secretStore.delete('aflyx.apiToken');
    vscode.window.showInformationMessage('AflyxCode API token removed from VS Code SecretStorage.');
  }));
  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 20);
  status.text = '$(hubot) AflyxCode';
  status.command = 'aflyx.serverStatus';
  status.show();
  context.subscriptions.push(status);
  const explorer = new AflyxWorkspaceProvider();
  context.subscriptions.push(vscode.window.registerTreeDataProvider('aflyx.explorer', explorer));
  context.subscriptions.push(vscode.commands.registerCommand('aflyx.refreshWorkspace', () => explorer.refresh()));
  context.subscriptions.push(vscode.commands.registerCommand('aflyx.openWorkspaceFile', async (filePath: string) => {
    try {
      if (!filePath || filePath.startsWith('/') || filePath.includes('\\') || /^[A-Za-z]:/.test(filePath) || filePath.split('/').some(part => !part || part === '..' || part === '.' || part.includes(':'))) throw new Error('Server returned an unsafe workspace path.');
      const root = vscode.workspace.workspaceFolders?.[0]?.uri;
      if (!root) throw new Error('Open the same workspace directory that AflyxCode server was started from.');
      const uri = vscode.Uri.joinPath(root, ...filePath.split('/'));
      const doc = await vscode.workspace.openTextDocument(uri);
      await vscode.window.showTextDocument(doc);
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.capabilities', async () => {
    try {
      const result = await api('/v1/capabilities') as { capabilities: Record<string, unknown>; limits: Record<string, unknown>; granted_scopes: string[] };
      const doc = await vscode.workspace.openTextDocument({ language: 'json', content: JSON.stringify(result, null, 2) });
      await vscode.window.showTextDocument(doc, { preview: true });
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.securityPolicy', async () => {
    try {
      const result = await api('/v1/security/policy');
      const doc = await vscode.workspace.openTextDocument({ language: 'json', content: JSON.stringify(result, null, 2) });
      await vscode.window.showTextDocument(doc, { preview: true });
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.newWorkflow', async () => {
    const template = {
      name: 'project-check',
      trigger: { type: 'manual' },
      actions: [{ kind: 'process', program: 'git', args: ['status', '--short'], cwd: '.', timeout_seconds: 30 }],
      max_runtime_seconds: 60,
      enabled: false
    };
    const doc = await vscode.workspace.openTextDocument({ language: 'json', content: JSON.stringify(template, null, 2) });
    await vscode.window.showTextDocument(doc);
    vscode.window.showInformationMessage('Draft only: submit it for approval; creation does not enable execution.');
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.validateWorkflow', async () => {
    const editor = vscode.window.activeTextEditor;
    if (!editor || editor.document.languageId !== 'json') { vscode.window.showWarningMessage('Open a workflow JSON draft first.'); return; }
    try {
      const spec = JSON.parse(editor.document.getText());
      const result = await api('/v1/local/workflows/validate', { method: 'POST', body: JSON.stringify(spec) });
      const doc = await vscode.workspace.openTextDocument({ language: 'json', content: JSON.stringify(result, null, 2) });
      await vscode.window.showTextDocument(doc, { preview: true });
      vscode.window.showInformationMessage('Validation only: no workflow was stored, approved or executed.');
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.submitWorkflow', async () => {
    const editor = vscode.window.activeTextEditor;
    if (!editor || editor.document.languageId !== 'json') { vscode.window.showWarningMessage('Open a workflow JSON draft first.'); return; }
    try {
      const spec = JSON.parse(editor.document.getText());
      const result = await api('/v1/local/workflows', { method: 'POST', body: JSON.stringify(spec) });
      const doc = await vscode.workspace.openTextDocument({ language: 'json', content: JSON.stringify(result, null, 2) });
      await vscode.window.showTextDocument(doc, { preview: true });
      vscode.window.showInformationMessage('Workflow stored pending explicit approval.');
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.workflows', async () => {
    try {
      const result = await api('/v1/local/workflows') as { workflows: Array<{id:string;name:string;approved:boolean;enabled:boolean}> };
      if (!result.workflows.length) { vscode.window.showInformationMessage('No local workflows found.'); return; }
      const selected = await vscode.window.showQuickPick(result.workflows.map(w => ({ label: w.name || w.id, description: `${w.approved ? 'approved' : 'pending'} · ${w.enabled ? 'enabled' : 'disabled'}`, workflow: w })), { placeHolder: 'Select an AflyxCode workflow' });
      if (!selected) return;
      const action = await vscode.window.showQuickPick(['Approve and enable', 'Run now', 'Disable', 'View run history'], { placeHolder: selected.workflow.name });
      if (!action) return;
      if (action === 'Approve and enable' || action === 'Run now') {
        const confirm = await vscode.window.showWarningMessage(`${action}: ${selected.workflow.name}?`, { modal: true }, 'Continue');
        if (confirm !== 'Continue') return;
      }
      const suffix = action === 'Approve and enable' ? 'approve' : action === 'Run now' ? 'run' : action === 'Disable' ? 'disable' : 'runs';
      const data = suffix === 'runs' ? await api(`/v1/local/workflows/${encodeURIComponent(selected.workflow.id)}/runs`) : await api(`/v1/local/workflows/${encodeURIComponent(selected.workflow.id)}/${suffix}`, { method: 'POST' });
      const doc = await vscode.workspace.openTextDocument({ language: 'json', content: JSON.stringify(data, null, 2) });
      await vscode.window.showTextDocument(doc, { preview: true });
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));


  context.subscriptions.push(vscode.commands.registerCommand('aflyx.mcpTools', async () => {
    try {
      const data = await api('/v1/mcp/servers') as { servers: Array<{name:string;transport:string;enabled:boolean;invocation_enabled:boolean}> };
      const servers = data.servers.filter(s => s.enabled);
      if (!servers.length) { vscode.window.showInformationMessage('No enabled MCP servers are configured in aflyx.toml.'); return; }
      const chosen = await vscode.window.showQuickPick(servers.map(s => ({ label:s.name, description:`${s.transport} · ${s.invocation_enabled?'has allowlisted tools':'discovery only'}`, server:s })), { placeHolder:'Select configured MCP server' });
      if (!chosen) return;
      const result = await api(`/v1/mcp/${encodeURIComponent(chosen.server.name)}/tools`);
      const doc = await vscode.workspace.openTextDocument({ language:'json', content:JSON.stringify(result,null,2) });
      await vscode.window.showTextDocument(doc,{preview:true});
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.mcpCall', async () => {
    try {
      const data = await api('/v1/mcp/servers') as { servers:Array<{name:string;enabled:boolean;allowed_tools:string[]}> };
      const candidates = data.servers.filter(s => s.enabled && s.allowed_tools.length);
      if (!candidates.length) { vscode.window.showInformationMessage('No MCP tools are allowlisted. Add exact names to aflyx.toml and grant mcp:call.'); return; }
      const selectedServer = await vscode.window.showQuickPick(candidates.map(s => ({label:s.name,server:s})),{placeHolder:'Select MCP server'});
      if (!selectedServer) return;
      const discovered = await api(`/v1/mcp/${encodeURIComponent(selectedServer.server.name)}/tools`) as {tools:Array<{name:string;description?:string;allowed:boolean}>};
      const allowed = discovered.tools.filter(t => t.allowed);
      if (!allowed.length) { vscode.window.showInformationMessage('The server exposes no tools matching its exact allowlist.'); return; }
      const selectedTool = await vscode.window.showQuickPick(allowed.map(t => ({label:t.name,description:t.description||'',tool:t})),{placeHolder:'Select allowlisted tool'});
      if (!selectedTool) return;
      const raw = await vscode.window.showInputBox({prompt:'JSON object with tool arguments',value:'{}',ignoreFocusOut:true});
      if (raw === undefined) return;
      const args = JSON.parse(raw);
      if (!args || typeof args !== 'object' || Array.isArray(args)) throw new Error('Tool arguments must be a JSON object.');
      const confirm = await vscode.window.showWarningMessage(`Invoke ${selectedServer.server.name}/${selectedTool.tool.name}? This may have external side effects.`,{modal:true},'Invoke');
      if (confirm !== 'Invoke') return;
      const result = await api(`/v1/mcp/${encodeURIComponent(selectedServer.server.name)}/call`,{method:'POST',body:JSON.stringify({tool:selectedTool.tool.name,arguments:args})});
      const doc = await vscode.workspace.openTextDocument({language:'json',content:JSON.stringify(result,null,2)});
      await vscode.window.showTextDocument(doc,{preview:true});
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.serverStatus', async () => {
    try {
      const health = await api('/health') as { ok: boolean; version: string };
      const info = await api('/v1/status') as { daily_cost_usd: number; daily_budget_usd: number; provider_count: number };
      vscode.window.showInformationMessage(`AflyxCode server ${health.version} · ${info.provider_count} providers · $${info.daily_cost_usd.toFixed(4)} / $${info.daily_budget_usd.toFixed(2)} today`);
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.ask', async () => {
    const editor = vscode.window.activeTextEditor;
    const selection = editor?.document.getText(editor.selection) || '';
    const question = await vscode.window.showInputBox({ prompt: 'What should AflyxCode do with the selection?', value: selection ? 'Explain and suggest improvements' : '' });
    if (!question) return;
    const projectContext = selection ? `Selected code:\n${selection}` : `Workspace: ${vscode.workspace.workspaceFolders?.[0]?.uri.fsPath || 'none'}`;
    try {
      const result = await api('/v1/chat', { method: 'POST', body: JSON.stringify({ messages: [
        { role: 'system', content: 'You are AflyxCode, a careful software engineering agent. Do not claim to have edited files unless a write tool was explicitly used.' },
        { role: 'user', content: `${question}\n\n${projectContext}` }
      ] }) }) as { response: { content: string; provider: string; usage: { cost_usd: number } } };
      const doc = await vscode.workspace.openTextDocument({ language: 'markdown', content: `# AflyxCode\n\nProvider: ${result.response.provider} · Estimated cost: $${result.response.usage.cost_usd.toFixed(6)}\n\n${result.response.content}` });
      await vscode.window.showTextDocument(doc, { preview: true });
    } catch (e) { vscode.window.showErrorMessage(String(e)); }
  }));

  context.subscriptions.push(vscode.commands.registerCommand('aflyx.reviewDiff', async () => {
    const folders = vscode.workspace.workspaceFolders;
    if (!folders?.length) { vscode.window.showWarningMessage('Open a workspace first.'); return; }
    const terminal = vscode.window.createTerminal({ name: 'AflyxCode · Git diff', cwd: folders[0].uri });
    terminal.show(); terminal.sendText('git diff --');
  }));
}
export function deactivate() {}
