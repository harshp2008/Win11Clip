# Security Policy

## Supported Versions

| Version | Supported          |
| ------- | ------------------ |
| 0.7.x   | :white_check_mark: |
| < 0.7   | :x:                |

## Reporting a Vulnerability

We take security seriously. If you discover a security vulnerability, please follow these steps:

### 🔒 Private Disclosure

**Do NOT open a public issue for security vulnerabilities.**

Instead, please report security issues through
[GitHub's private vulnerability reporting](https://github.com/harshp2008/Win11Clip/security/advisories/new).

### 📝 What to Include

When reporting a vulnerability, please include:

- **Description** of the vulnerability
- **Steps to reproduce** the issue
- **Potential impact** of the vulnerability
- **Suggested fix** (if you have one)
- **Your contact information** for follow-up questions

### ⏱️ Response Timeline

- **Initial Response**: Within 48 hours
- **Status Update**: Within 1 week
- **Fix Timeline**: Depends on severity
  - Critical: 24-72 hours
  - High: 1 week
  - Medium: 2 weeks
  - Low: Next release

### 🎁 Recognition

We appreciate security researchers who help keep our project safe. With your permission, we will:

- Acknowledge your contribution in release notes
- Add you to our security hall of fame (if created in the future)

## Security Best Practices

When using Win11Clip:

1. **Keep Updated**: Always use the latest version
2. **Build from Source**: When possible, verify the source code
3. **Check Signatures**: Verify release artifacts when available
4. **Report Issues**: Help us by reporting any suspicious behavior

## Known Security Considerations

### Clipboard Data

- Clipboard history is stored **locally only**, in `~/.local/share/win11clip/history.json`
  (it survives a restart; "Clear all" in the popup removes every item that is not pinned)
- Win11Clip itself makes no network requests. If you use [clipsync](../docs/clipsync.md), clipsync
  (a separate program) syncs the clipboard between your devices; Win11Clip only talks to it on
  this machine
- Sensitive data copied to clipboard will be stored in history

### Permissions

- **Global hotkey capture**: Required for global shortcuts (Super+V, Ctrl+Alt+V, Super+.)
- **/dev/uinput**: the paste keystroke is sent through a virtual keyboard (the Setup Wizard
  checks the permission)
- **System tray**: For background operation
- **Clipboard access**: Core functionality

### Wayland Security

On Wayland, clipboard access follows the compositor's security model, which may restrict access to clipboard contents from background applications in some configurations.

---

Thank you for helping keep Win11Clip secure! 🔐
