# Win11Clip - Makefile
# Cross-distro build and install for Ubuntu, Debian, Fedora, and Arch Linux
#
# Note: PREFIX defaults to /usr/local for manual installs (Linux convention).
#       Package managers (deb/rpm) use PREFIX=/usr automatically during build.
#       To install system-wide like a package: sudo make install PREFIX=/usr

SHELL := /bin/bash
# The command on the PATH; the real binary is $(APP_NAME)-bin, the desktop file and icons are named
# after the app id. OLD_NAME is what the app was called before it was Win11Clip: `make install`
# removes its files and `make uninstall` removes them too.
APP_NAME := win11clip
APP_ID := io.github.harshp2008.win11clip
APP_DISPLAY_NAME := Win11Clip
OLD_NAME := win11-clipboard-history
PREFIX ?= /usr/local
LIBDIR := $(PREFIX)/lib
BINDIR := $(PREFIX)/bin
DATADIR := $(PREFIX)/share
DESTDIR ?=
# `make install` also installs the bundled spawn-at into BINDIR. scripts/install.sh passes
# INSTALL_SPAWN_AT=no because it manages the copy in ~/.local/bin itself.
INSTALL_SPAWN_AT ?= yes
# Stops the running app by exact executable name, for the new name and the old one. `pkill -x` with the
# old names matches nothing: the kernel keeps 15 characters of a process name and procps refuses longer
# patterns. So take the processes named like the first 15 characters of each name and compare the
# executable's real name. Usage: $(KILL_APP) [-9]
KILL_APP = $(SHELL) -c 'for c in win11-clipboard win11clip-bin win11clip.AppIm; do for p in $$(pgrep -x $$c 2>/dev/null); do n=$$(readlink /proc/$$p/exe 2>/dev/null) || continue; n=$${n% (deleted)}; case "$${n\#\#*/}" in $(APP_NAME)-bin|$(APP_NAME).AppImage|$(OLD_NAME)-bin|$(OLD_NAME).AppImage) kill $$1 $$p 2>/dev/null;; esac; done; done; true' kill_app

# Detect distro
DISTRO := $(shell \
	if [ -f /etc/os-release ]; then \
		. /etc/os-release && echo $$ID; \
	elif [ -f /etc/debian_version ]; then \
		echo "debian"; \
	elif [ -f /etc/fedora-release ]; then \
		echo "fedora"; \
	elif [ -f /etc/arch-release ]; then \
		echo "arch"; \
	else \
		echo "unknown"; \
	fi)

# Colors for pretty output
CYAN := \033[0;36m
GREEN := \033[0;32m
YELLOW := \033[0;33m
RED := \033[0;31m
RESET := \033[0m

.PHONY: all help deps deps-ubuntu deps-debian deps-fedora deps-arch \
        rust node check-deps test-deps dev build install uninstall remove-old-name clean clean-first-run run \
        lint format test release

all: build

# Release a new version (usage: make release VERSION=x.y.z)
release:
ifndef VERSION
	$(error VERSION is required. Usage: make release VERSION=x.y.z)
endif
	@./scripts/release.sh $(VERSION)

help:
	@echo -e "$(CYAN)╔════════════════════════════════════════════════════════════════╗$(RESET)"
	@echo -e "$(CYAN)║     $(APP_DISPLAY_NAME) - Build Commands                                              ║$(RESET)"
	@echo -e "$(CYAN)╚════════════════════════════════════════════════════════════════╝$(RESET)"
	@echo ""
	@echo -e "$(GREEN)Setup:$(RESET)"
	@echo "  make deps        - Install system dependencies (auto-detect distro)"
	@echo "  make deps-ubuntu - Install dependencies for Ubuntu"
	@echo "  make deps-debian - Install dependencies for Debian"
	@echo "  make deps-fedora - Install dependencies for Fedora"
	@echo "  make deps-arch   - Install dependencies for Arch Linux"
	@echo "  make rust        - Install Rust via rustup"
	@echo "  make node        - Install Node.js via nvm"
	@echo ""
	@echo -e "$(GREEN)Development:$(RESET)"
	@echo "  make dev         - Run in development mode (hot reload)"
	@echo "  make run         - Run the development version (clean env)"
	@echo "  make build       - Build production release"
	@echo "  make lint        - Run linters"
	@echo "  make format      - Format code"
	@echo ""
	@echo -e "$(GREEN)Installation:$(RESET)"
	@echo "  make install     - Install to system (requires sudo)"
	@echo "  make uninstall   - Remove from system (requires sudo)"
	@echo ""
	@echo -e "$(GREEN)Maintenance:$(RESET)"
	@echo "  make clean          - Remove build artifacts and first-run config"
	@echo "  make clean-first-run - Reset first-run config (shows Setup Wizard again)"
	@echo "  make check-deps     - Verify all dependencies are installed"
	@echo ""
	@echo -e "$(GREEN)Release:$(RESET)"
	@echo "  make release VERSION=x.y.z - Bump version, commit, tag, and push"
	@echo ""
	@echo -e "$(YELLOW)Detected distro: $(DISTRO)$(RESET)"

# ============================================================================
# Dependencies
# ============================================================================

deps:
	@echo -e "$(CYAN)Detected distribution: $(DISTRO)$(RESET)"
ifeq ($(DISTRO),ubuntu)
	@$(MAKE) deps-ubuntu
else ifeq ($(DISTRO),debian)
	@$(MAKE) deps-debian
else ifeq ($(DISTRO),fedora)
	@$(MAKE) deps-fedora
else ifeq ($(DISTRO),arch)
	@$(MAKE) deps-arch
else ifeq ($(DISTRO),manjaro)
	@$(MAKE) deps-arch
else ifeq ($(DISTRO),endeavouros)
	@$(MAKE) deps-arch
else ifeq ($(DISTRO),linuxmint)
	@$(MAKE) deps-ubuntu
else ifeq ($(DISTRO),pop)
	@$(MAKE) deps-ubuntu
else
	@echo -e "$(RED)Unknown distribution: $(DISTRO)$(RESET)"
	@echo "Please install dependencies manually. See README.md"
	@exit 1
endif

deps-ubuntu deps-debian:
	@echo -e "$(CYAN)Installing dependencies for Ubuntu/Debian...$(RESET)"
	sudo apt update
	sudo apt install -y \
		libwebkit2gtk-4.1-dev \
		build-essential \
		curl \
		wget \
		file \
		libssl-dev \
		libayatana-appindicator3-dev \
		librsvg2-dev \
		libxdo-dev \
		libgtk-3-dev \
		libglib2.0-dev \
		xclip \
		wl-clipboard \
		pkg-config
	@echo -e "$(GREEN)✓ Dependencies installed successfully$(RESET)"

deps-fedora:
	@echo -e "$(CYAN)Installing dependencies for Fedora...$(RESET)"
	sudo dnf install -y \
		webkit2gtk4.1-devel \
		openssl-devel \
		curl \
		wget \
		file \
		libayatana-appindicator-gtk3-devel \
		librsvg2-devel \
		libxdo-devel \
		gtk3-devel \
		glib2-devel \
		xclip \
		wl-clipboard \
		pkg-config \
		@development-tools
	@echo -e "$(GREEN)✓ Dependencies installed successfully$(RESET)"

deps-arch:
	@echo -e "$(CYAN)Installing dependencies for Arch Linux...$(RESET)"
	sudo pacman -Syu --needed --noconfirm \
		webkit2gtk-4.1 \
		base-devel \
		curl \
		wget \
		file \
		openssl \
		libayatana-appindicator \
		librsvg \
		xdotool \
		gtk3 \
		glib2 \
		xclip \
		wl-clipboard \
		pkgconf
	@echo -e "$(GREEN)✓ Dependencies installed successfully$(RESET)"

rust:
	@echo -e "$(CYAN)Installing Rust via rustup...$(RESET)"
	@if command -v rustc &> /dev/null; then \
		echo -e "$(YELLOW)Rust is already installed: $$(rustc --version)$(RESET)"; \
	else \
		curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y; \
		echo -e "$(GREEN)✓ Rust installed. Run 'source ~/.cargo/env' to update PATH$(RESET)"; \
	fi

node:
	@echo -e "$(CYAN)Installing Node.js via nvm...$(RESET)"
	@if command -v node &> /dev/null; then \
		echo -e "$(YELLOW)Node.js is already installed: $$(node --version)$(RESET)"; \
	else \
		curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.1/install.sh | bash; \
		export NVM_DIR="$$HOME/.nvm"; \
		[ -s "$$NVM_DIR/nvm.sh" ] && \. "$$NVM_DIR/nvm.sh"; \
		nvm install 20; \
		echo -e "$(GREEN)✓ Node.js installed$(RESET)"; \
	fi

check-deps test-deps:
	@echo -e "$(CYAN)Checking dependencies...$(RESET)"
	@echo ""
	@printf "%-25s %-15s %s\n" "Dependency" "Status" "Version/Details"
	@printf "%-25s %-15s %s\n" "----------" "------" "---------------"
	@command -v rustc &> /dev/null && printf "%-25s $(GREEN)%-15s$(RESET) %s\n" "Rust" "[FOUND]" "$$(rustc --version)" || printf "%-25s $(RED)%-15s$(RESET) %s\n" "Rust" "[MISSING]" "not found"
	@command -v cargo &> /dev/null && printf "%-25s $(GREEN)%-15s$(RESET) %s\n" "Cargo" "[FOUND]" "$$(cargo --version)" || printf "%-25s $(RED)%-15s$(RESET) %s\n" "Cargo" "[MISSING]" "not found"
	@command -v node &> /dev/null && printf "%-25s $(GREEN)%-15s$(RESET) %s\n" "Node.js" "[FOUND]" "$$(node --version)" || printf "%-25s $(RED)%-15s$(RESET) %s\n" "Node.js" "[MISSING]" "not found"
	@command -v npm &> /dev/null && printf "%-25s $(GREEN)%-15s$(RESET) %s\n" "npm" "[FOUND]" "$$(npm --version)" || printf "%-25s $(RED)%-15s$(RESET) %s\n" "npm" "[MISSING]" "not found"
	@command -v pkg-config &> /dev/null && printf "%-25s $(GREEN)%-15s$(RESET) %s\n" "pkg-config" "[FOUND]" "$$(pkg-config --version)" || printf "%-25s $(RED)%-15s$(RESET) %s\n" "pkg-config" "[MISSING]" "not found"
	@echo ""
	@printf "%-25s %-15s %s\n" "C Library (pkg-config)" "Status" ""
	@printf "%-25s %-15s %s\n" "----------------------" "------" ""
	@pkg-config --exists webkit2gtk-4.1 2>/dev/null && printf "%-25s $(GREEN)%-15s$(RESET)\n" "webkit2gtk-4.1" "[FOUND]" || (pkg-config --exists webkit2gtk-4.0 2>/dev/null && printf "%-25s $(YELLOW)%-15s$(RESET) %s\n" "webkit2gtk-4.0" "[FOUND]" "(legacy)" || printf "%-25s $(RED)%-15s$(RESET)\n" "webkit2gtk-4.1" "[MISSING]")
	@pkg-config --exists gtk+-3.0 2>/dev/null && printf "%-25s $(GREEN)%-15s$(RESET)\n" "gtk+-3.0" "[FOUND]" || printf "%-25s $(RED)%-15s$(RESET)\n" "gtk+-3.0" "[MISSING]"
	@pkg-config --exists ayatana-appindicator3-0.1 2>/dev/null && printf "%-25s $(GREEN)%-15s$(RESET)\n" "ayatana-appindicator3-0.1" "[FOUND]" || (pkg-config --exists appindicator3-0.1 2>/dev/null && printf "%-25s $(YELLOW)%-15s$(RESET) %s\n" "appindicator3-0.1" "[FOUND]" "(legacy)" || printf "%-25s $(RED)%-15s$(RESET)\n" "ayatana-appindicator3-0.1" "[MISSING]")
	@pkg-config --exists librsvg-2.0 2>/dev/null && printf "%-25s $(GREEN)%-15s$(RESET)\n" "librsvg-2.0" "[FOUND]" || printf "%-25s $(RED)%-15s$(RESET)\n" "librsvg-2.0" "[MISSING]"
	@pkg-config --exists openssl 2>/dev/null && printf "%-25s $(GREEN)%-15s$(RESET)\n" "openssl" "[FOUND]" || printf "%-25s $(RED)%-15s$(RESET)\n" "openssl" "[MISSING]"
	@(pkg-config --exists libxdo 2>/dev/null || [ -f /usr/include/xdo.h ] || ldconfig -p 2>/dev/null | grep -q libxdo) && printf "%-25s $(GREEN)%-15s$(RESET)\n" "libxdo" "[FOUND]" || printf "%-25s $(RED)%-15s$(RESET)\n" "libxdo" "[MISSING]"
	@pkg-config --exists libudev 2>/dev/null && printf "%-25s $(GREEN)%-15s$(RESET)\n" "libudev" "[FOUND]" || printf "%-25s $(RED)%-15s$(RESET)\n" "libudev" "[MISSING]"
	@echo ""
# Development
# ============================================================================

dev: node_modules
	@echo -e "$(CYAN)Starting development server...$(RESET)"
	@./scripts/run-dev.sh

run: node_modules
	@echo -e "$(CYAN)Running with clean environment...$(RESET)"
	@./scripts/run-dev.sh

node_modules: package.json
	@echo -e "$(CYAN)Installing npm dependencies...$(RESET)"
	npm install
	@touch node_modules

# ============================================================================
# Build
# ============================================================================

build: node_modules
	@echo -e "$(CYAN)Building production release...$(RESET)"
	npm run tauri:build
	@echo -e "$(GREEN)✓ Build complete!$(RESET)"
	@echo -e "$(YELLOW)Packages available in: src-tauri/target/release/bundle/$(RESET)"

# ============================================================================
# Install / Uninstall
# ============================================================================

install-extension:
	@echo -e "$(CYAN)Installing GNOME Shell extension...$(RESET)"
	@mkdir -p $(DESTDIR)/usr/share/gnome-shell/extensions/win11-clipboard-bridge@harshp2008.github.com
	install -Dm644 extensions/win11-clipboard-bridge@harshp2008.github.com/metadata.json $(DESTDIR)/usr/share/gnome-shell/extensions/win11-clipboard-bridge@harshp2008.github.com/metadata.json
	install -Dm644 extensions/win11-clipboard-bridge@harshp2008.github.com/extension.js $(DESTDIR)/usr/share/gnome-shell/extensions/win11-clipboard-bridge@harshp2008.github.com/extension.js

enable-extension:
	@echo -e "$(CYAN)Enabling GNOME Shell extension...$(RESET)"
	@gnome-extensions disable win11-clipboard-bridge@harshp2008.github.com 2>/dev/null || true
	@gnome-extensions enable win11-clipboard-bridge@harshp2008.github.com 2>/dev/null || true

install: install-extension enable-extension
	@echo -e "$(CYAN)Installing $(APP_NAME)...$(RESET)"
	@if [ ! -f "src-tauri/target/release/$(APP_NAME)-bin" ]; then \
		echo -e "$(RED)Error: Release binary 'src-tauri/target/release/$(APP_NAME)-bin' not found.$(RESET)"; \
		echo -e "$(RED)Run 'npm run tauri:build' or 'make build' as your normal user first.$(RESET)"; \
		exit 1; \
	fi
	@# Stop any running instance, by the executable's exact name only (KILL_APP, never killall or pkill -f)
	@$(KILL_APP) -9
	@# Install binary to lib directory
	@mkdir -p $(DESTDIR)$(LIBDIR)/$(APP_NAME)
	install -Dm755 src-tauri/target/release/$(APP_NAME)-bin $(DESTDIR)$(LIBDIR)/$(APP_NAME)/$(APP_NAME)-bin
	@# Install wrapper script to bin
	install -Dm755 src-tauri/bundle/linux/wrapper.sh $(DESTDIR)$(BINDIR)/$(APP_NAME)
	@# Install spawn-at utility, unless a newer one is already there (never downgrade)
	@if [ "$(INSTALL_SPAWN_AT)" = "no" ]; then \
		echo "Not installing spawn-at into $(BINDIR) (INSTALL_SPAWN_AT=no)"; \
	else \
		bundled=$$(bundled-deps/bin/spawn-at -V 2>/dev/null | sed -n '1s/^spawn-at //p'); \
		existing=$$($(DESTDIR)$(BINDIR)/spawn-at -V 2>/dev/null | sed -n '1s/^spawn-at //p'); \
		if [ -n "$$bundled" ] && [ -n "$$existing" ] && [ "$$(printf '%s\n%s\n' "$$existing" "$$bundled" | sort -V | tail -n 1)" = "$$existing" ]; then \
			echo "Keeping spawn-at $$existing already installed (bundled is $$bundled)"; \
	else \
			install -Dm755 bundled-deps/bin/spawn-at $(DESTDIR)$(BINDIR)/spawn-at; \
		fi; \
	fi
	@# Set executable permissions
	chmod +x $(DESTDIR)$(BINDIR)/$(APP_NAME)
	@if [ -d "$(DESTDIR)/usr/bin" ]; then ln -sf $(DESTDIR)$(BINDIR)/$(APP_NAME) $(DESTDIR)/usr/bin/$(APP_NAME); fi
	@# Install icons
	install -Dm644 src-tauri/icons/128x128.png $(DESTDIR)$(DATADIR)/icons/hicolor/128x128/apps/$(APP_ID).png
	install -Dm644 src-tauri/icons/icon.png $(DESTDIR)$(DATADIR)/icons/hicolor/256x256/apps/$(APP_ID).png
	install -Dm644 src-tauri/icons/icon.svg $(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/$(APP_ID).svg
	install -Dm644 src-tauri/bundle/linux/$(APP_ID).metainfo.xml $(DESTDIR)$(DATADIR)/metainfo/$(APP_ID).metainfo.xml
	@# Create udev rules for input devices and uinput
	@mkdir -p $(DESTDIR)/etc/udev/rules.d
	install -Dm644 src-tauri/bundle/linux/99-win11-clipboard-input.rules $(DESTDIR)/etc/udev/rules.d/
	@# Ensure uinput loads on boot (use same filename as postinst/postrm)
	@mkdir -p $(DESTDIR)/etc/modules-load.d
	@echo "uinput" > $(DESTDIR)/etc/modules-load.d/win11-clipboard.conf
	@# Load module and reload udev only when installing on live system (not in DESTDIR/fakeroot)
	@if [ -z "$$(printf '%s' "$(DESTDIR)")" ]; then \
		modprobe uinput 2>/dev/null || true; \
		udevadm control --reload-rules 2>/dev/null || true; \
		udevadm trigger 2>/dev/null || true; \
		udevadm trigger --subsystem-match=misc --action=change 2>/dev/null || true; \
	fi
	@# Ensure input group exists and add user (only on live system, not in DESTDIR/fakeroot)
	@if [ -z "$$(printf '%s' "$(DESTDIR)")" ]; then \
		getent group input >/dev/null 2>&1 || groupadd input; \
		if [ -n "$$SUDO_USER" ]; then \
			if groups $$SUDO_USER 2>/dev/null | grep -q '\binput\b'; then \
				echo -e "$(GREEN)✓ User $$SUDO_USER already in input group$(RESET)"; \
			else \
				usermod -aG input $$SUDO_USER; \
				echo -e "$(GREEN)✓ Added $$SUDO_USER to input group$(RESET)"; \
			fi; \
		fi; \
	fi
	@# Install desktop entry
	@mkdir -p $(DESTDIR)$(DATADIR)/applications
	install -Dm644 src-tauri/bundle/linux/$(APP_ID).desktop $(DESTDIR)$(DATADIR)/applications/
	@# The files of the old name that no package owns (a source build of an earlier version)
	@$(MAKE) --no-print-directory remove-old-name DESTDIR="$(DESTDIR)" PREFIX="$(PREFIX)"
	@update-desktop-database $(DESTDIR)$(DATADIR)/applications 2>/dev/null || true
	@gtk-update-icon-cache -f -t $(DESTDIR)$(DATADIR)/icons/hicolor 2>/dev/null || true
	@# Configure spawn-at auto-update on login (only on live system, not in DESTDIR/fakeroot).
	@# `spawn-at install` is deliberately not run here: as root it only fills /root (a root-owned copy
	@# of the binary and an extension nobody loads). scripts/install.sh deploys the extension as the user.
	@if [ -z "$$(printf '%s' "$(DESTDIR)")" ]; then \
		if [ -n "$$SUDO_USER" ]; then \
			user_home=$$(getent passwd $$SUDO_USER | cut -d: -f6); \
			mkdir -p "$$user_home/.config/autostart"; \
			printf "[Desktop Entry]\nType=Application\nName=spawn-at Auto Update\nExec=sh -c 'sleep 10 && (spawn-at update --headless || ~/.local/bin/spawn-at update --headless || /usr/local/bin/spawn-at update --headless)'\nHidden=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\nComment=Automatically check and install spawn-at updates on login\n" > "$$user_home/.config/autostart/spawn-at-autoupdate.desktop"; \
			chown $$SUDO_USER:$$SUDO_USER "$$user_home/.config/autostart/spawn-at-autoupdate.desktop" 2>/dev/null || true; \
		fi; \
	fi
	@echo -e "$(GREEN)✓ Installed successfully$(RESET)"
	@echo ""
	@echo -e "$(GREEN)╔════════════════════════════════════════════════════════════════╗$(RESET)"
	@echo -e "$(GREEN)║     ✓ Installed! Find '$(APP_DISPLAY_NAME)' in your app menu.             ║$(RESET)"
	@echo -e "$(GREEN)╚════════════════════════════════════════════════════════════════╝$(RESET)"
	@echo ""
	@echo "The app will guide you through setup on first run."
	@echo "You may need to log out and back in for input permissions to take effect."
	@echo -e "$(YELLOW)Please log out and log back in once to enable the GNOME Shell companion extension.$(RESET)"
	@echo ""

# Removes the files of the old name ($(OLD_NAME)) that no package owns: the launcher, the library
# folder, the menu entry and the icons that a source build of an earlier version put in place, and the
# /usr/bin link. Files an installed package owns are left to that package. User data is never touched.
remove-old-name:
	@for f in $(DESTDIR)$(BINDIR)/$(OLD_NAME) $(DESTDIR)$(BINDIR)/$(OLD_NAME)-bin \
	    $(DESTDIR)/usr/bin/$(OLD_NAME) $(DESTDIR)/usr/bin/$(OLD_NAME)-bin \
	    $(DESTDIR)/usr/local/bin/$(OLD_NAME) $(DESTDIR)/usr/local/bin/$(OLD_NAME)-bin \
	    $(DESTDIR)$(DATADIR)/applications/$(OLD_NAME).desktop \
	    $(DESTDIR)/usr/local/share/applications/$(OLD_NAME).desktop $(DESTDIR)/usr/share/applications/$(OLD_NAME).desktop \
	    $(DESTDIR)$(DATADIR)/icons/hicolor/128x128/apps/$(OLD_NAME).png $(DESTDIR)$(DATADIR)/icons/hicolor/256x256/apps/$(OLD_NAME).png \
	    $(DESTDIR)/usr/local/share/icons/hicolor/128x128/apps/$(OLD_NAME).png $(DESTDIR)/usr/local/share/icons/hicolor/256x256/apps/$(OLD_NAME).png \
	    $(DESTDIR)/usr/share/icons/hicolor/128x128/apps/$(OLD_NAME).png $(DESTDIR)/usr/share/icons/hicolor/256x256/apps/$(OLD_NAME).png; do \
		if [ -e "$$f" ] || [ -L "$$f" ]; then \
			if [ -z "$(DESTDIR)" ] && command -v dpkg >/dev/null 2>&1 && dpkg -S "$$f" >/dev/null 2>&1; then continue; fi; \
			rm -f "$$f" && echo "Removed $$f (old name $(OLD_NAME))"; \
		fi; \
	done
	@for d in $(DESTDIR)$(LIBDIR)/$(OLD_NAME) $(DESTDIR)/usr/local/lib/$(OLD_NAME); do \
		if [ -d "$$d" ]; then \
			if [ -z "$(DESTDIR)" ] && command -v dpkg >/dev/null 2>&1 && dpkg -S "$$d/$(OLD_NAME)-bin" >/dev/null 2>&1; then continue; fi; \
			rm -rf "$$d" && echo "Removed $$d (old name $(OLD_NAME))"; \
		fi; \
	done

uninstall:
	@echo -e "$(CYAN)Uninstalling $(APP_NAME) (and the old name $(OLD_NAME), if it is installed)...$(RESET)"
	@# Stop any running instances first
	@$(KILL_APP)
	@# Give back the IBus emoji hotkey install.sh saved, before the state file is cleaned up.
	@# The script resolves the invoking user under sudo; never fail the uninstall over it.
	@if [ -f scripts/uninstall.sh ]; then bash scripts/uninstall.sh --restore-ibus-hotkey-only 2>/dev/null || true; fi
	@# Remove from specified PREFIX path
	rm -f $(DESTDIR)$(BINDIR)/$(APP_NAME)
	rm -f $(DESTDIR)$(BINDIR)/spawn-at
	rm -rf $(DESTDIR)$(LIBDIR)/$(APP_NAME)
	@# Also clean up common installation paths (in case installed with different PREFIX)
	@if [ "$(BINDIR)" != "/usr/local/bin" ]; then \
		rm -f $(DESTDIR)/usr/local/bin/$(APP_NAME) 2>/dev/null || true; \
		rm -rf $(DESTDIR)/usr/local/lib/$(APP_NAME) 2>/dev/null || true; \
	fi
	@if [ "$(BINDIR)" != "/usr/bin" ]; then \
		rm -f $(DESTDIR)/usr/bin/$(APP_NAME) 2>/dev/null || true; \
		rm -rf $(DESTDIR)/usr/lib/$(APP_NAME) 2>/dev/null || true; \
	fi
	rm -f $(DESTDIR)$(DATADIR)/icons/hicolor/128x128/apps/$(APP_ID).png
	rm -f $(DESTDIR)$(DATADIR)/icons/hicolor/256x256/apps/$(APP_ID).png
	rm -f $(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/$(APP_ID).svg
	rm -f $(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop
	rm -f $(DESTDIR)$(DATADIR)/metainfo/$(APP_ID).metainfo.xml
	@# Clean icons from all common share paths
	rm -f $(DESTDIR)/usr/local/share/icons/hicolor/128x128/apps/$(APP_ID).png 2>/dev/null || true
	rm -f $(DESTDIR)/usr/local/share/icons/hicolor/256x256/apps/$(APP_ID).png 2>/dev/null || true
	rm -f $(DESTDIR)/usr/share/icons/hicolor/128x128/apps/$(APP_ID).png 2>/dev/null || true
	rm -f $(DESTDIR)/usr/share/icons/hicolor/256x256/apps/$(APP_ID).png 2>/dev/null || true
	@# Clean desktop entries from all common paths
	rm -f $(DESTDIR)/usr/local/share/applications/$(APP_ID).desktop 2>/dev/null || true
	rm -f $(DESTDIR)/usr/share/applications/$(APP_ID).desktop 2>/dev/null || true
	@# Everything the old name left that no package owns
	@$(MAKE) --no-print-directory remove-old-name DESTDIR="$(DESTDIR)" PREFIX="$(PREFIX)"
	rm -f $(DESTDIR)/etc/udev/rules.d/99-win11-clipboard-input.rules
	rm -f $(DESTDIR)/etc/modules-load.d/uinput.conf
	rm -f $(DESTDIR)/etc/modules-load.d/win11-clipboard.conf
	@# Remove GNOME Shell companion bridge (Note: window-calls is kept intact as it's a general third-party extension)
	rm -rf $(DESTDIR)/usr/share/gnome-shell/extensions/win11-clipboard-bridge@harshp2008.github.com 2>/dev/null || true
	@for user_home in /home/*; do \
		if [ -d "$$user_home" ]; then \
			rm -rf "$$user_home/.local/share/gnome-shell/extensions/win11-clipboard-bridge@harshp2008.github.com" 2>/dev/null || true; \
		fi; \
	done
	@# Clean up registered custom keybindings in gsettings
	@if [ -n "$$SUDO_USER" ] && command -v gsettings >/dev/null 2>&1; then \
		sudo -u $$SUDO_USER env "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$$(id -u $$SUDO_USER)/bus" bash -c '\
		for id in win11-clipboard-history win11-clipboard-history-alt win11-clipboard-history-emoji win11clip win11clip-alt win11clip-emoji; do \
			gsettings reset "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/$$id/" name 2>/dev/null || true; \
			gsettings reset "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/$$id/" command 2>/dev/null || true; \
			gsettings reset "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/$$id/" binding 2>/dev/null || true; \
		done'; \
	fi
	@# Remove autostart entries for the user
	@if [ -n "$$SUDO_USER" ]; then \
		AUTOSTART_DIR=$$(getent passwd $$SUDO_USER | cut -d: -f6)/.config/autostart; \
		rm -f "$$AUTOSTART_DIR/$(APP_ID).desktop" 2>/dev/null || true; \
		rm -f "$$AUTOSTART_DIR/$(OLD_NAME).desktop" 2>/dev/null || true; \
		rm -f "$$AUTOSTART_DIR/win11clip-firstrun.desktop" 2>/dev/null || true; \
		rm -f "$$AUTOSTART_DIR/spawn-at-autoupdate.desktop" 2>/dev/null || true; \
		rm -f "$$AUTOSTART_DIR/spawn-at-update-check.desktop" 2>/dev/null || true; \
	fi
	@# Also remove for all users
	@for user_home in /home/*; do \
		if [ -d "$$user_home" ]; then \
			rm -f "$$user_home/.config/autostart/$(APP_ID).desktop" 2>/dev/null || true; \
			rm -f "$$user_home/.config/autostart/$(OLD_NAME).desktop" 2>/dev/null || true; \
			rm -f "$$user_home/.config/autostart/win11clip-firstrun.desktop" 2>/dev/null || true; \
			rm -f "$$user_home/.config/autostart/spawn-at-autoupdate.desktop" 2>/dev/null || true; \
			rm -f "$$user_home/.config/autostart/spawn-at-update-check.desktop" 2>/dev/null || true; \
		fi; \
	done
	@update-desktop-database $(DESTDIR)$(DATADIR)/applications 2>/dev/null || true
	@gtk-update-icon-cache -f -t $(DESTDIR)$(DATADIR)/icons/hicolor 2>/dev/null || true
	@echo -e "$(GREEN)✓ Uninstalled successfully$(RESET)"
	@echo "Your clipboard history and settings were NOT deleted: ~/.config/$(APP_NAME), ~/.local/share/$(APP_NAME) and"
	@echo "~/.cache/$(APP_NAME) (and the same folders named $(OLD_NAME), if you used the old name) are still there."

# ============================================================================
# Code Quality
# ============================================================================

lint:
	@echo -e "$(CYAN)Running linters...$(RESET)"
	npm run lint
	cd src-tauri && cargo clippy -- -D warnings

format:
	@echo -e "$(CYAN)Formatting code...$(RESET)"
	npm run format
	cd src-tauri && cargo fmt

# ============================================================================
# Clean
# ============================================================================

clean-first-run:
	@echo -e "$(CYAN)Cleaning first-run config...$(RESET)"
	@rm -f ~/.config/$(APP_NAME)/setup.json
	@echo -e "$(GREEN)✓ First-run config cleaned (Setup Wizard will show on next launch)$(RESET)"

clean: clean-first-run
	@echo -e "$(CYAN)Cleaning build artifacts...$(RESET)"
	rm -rf node_modules
	rm -rf dist
	rm -rf src-tauri/target
	@echo -e "$(GREEN)✓ Cleaned$(RESET)"
