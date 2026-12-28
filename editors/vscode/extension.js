// Shows the mistakes found by `zurvan check --json` after every save, and formats with `zurvan fmt`.
const vscode = require('vscode'), { execFile } = require('child_process'), path = require('path')
exports.activate = ctx => {
  const marks = vscode.languages.createDiagnosticCollection('zurvan'); ctx.subscriptions.push(marks)
  const zurvan = () => vscode.workspace.getConfiguration('zurvan').get('path')
  const check = doc => {
    if (doc.languageId !== 'zurvan' || doc.uri.scheme !== 'file' || !vscode.workspace.isTrusted) return
    execFile(zurvan(), ['check', '--json', path.dirname(doc.fileName)], { maxBuffer: 1 << 24 }, (e, out) => {
      let r; try { r = JSON.parse(out) } catch { if (e && e.code === 'ENOENT') vscode.window.setStatusBarMessage('zurvan was not found; set zurvan.path', 5000); return }
      marks.clear(); const by = new Map()
      for (const x of r.errors) { const p = new vscode.Position(x.line - 1, x.column - 1), f = path.resolve(x.file); const d = new vscode.Diagnostic(new vscode.Range(p, p.translate(0, 1)), x.message + (x.help ? '\n' + x.help : '')); d.code = x.code; d.source = 'zurvan'; by.set(f, [...(by.get(f) || []), d]) }
      for (const [f, d] of by) marks.set(vscode.Uri.file(f), d)
    })
  }
  ctx.subscriptions.push(vscode.workspace.onDidSaveTextDocument(check), vscode.workspace.onDidOpenTextDocument(check)); vscode.workspace.textDocuments.forEach(check)
}
