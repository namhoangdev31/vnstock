.DEFAULT_GOAL := help

# Colors for terminal output
BLUE   := \033[1;34m
GREEN  := \033[1;32m
YELLOW := \033[1;33m
RED    := \033[1;31m
RESET  := \033[0m

.PHONY: help install dev worker rust-dev cron-sync frontend build-frontend docker-up docker-build docker-down docker-logs docker-ps docker-restart db-migrate db-seed lint format check prek test clean

##@ Trợ giúp
help: ## Hiển thị danh sách các lệnh có sẵn
	@echo "$(BLUE)Vistocks Quantitative Engine - Makefile Commands$(RESET)"
	@echo ""
	@awk 'BEGIN {FS = ":.*##"; printf "Sử dụng: make $(GREEN)<lệnh>$(RESET)\n\n"} \
		/^[a-zA-Z_-]+:.*?##/ { printf "  $(GREEN)%-18s$(RESET) %s\n", $$1, $$2 } \
		/^##@/ { printf "\n$(BLUE)%s$(RESET)\n", substr($$0, 5) } ' $(MAKEFILE_LIST)

##@ Cài đặt & Khởi tạo
install: ## Tải dependencies cho Rust Backend (cargo fetch) và Frontend (pnpm)
	@echo "$(YELLOW)Fetching Rust Backend dependencies...$(RESET)"
	cd backend && cargo fetch
	@echo "$(YELLOW)Cài đặt Frontend dependencies...$(RESET)"
	pnpm install

##@ Phát triển Local
dev: ## Khởi chạy Rust Backend server (vistocks-backend serve, port 8800)
	cd backend && RUST_LOG=info RUST_LISTEN_ADDR=0.0.0.0:8800 cargo run -- serve

worker: ## Khởi chạy Rust 24/7 MarketWorker FSM (vistocks-backend worker)
	cd backend && RUST_LOG=info cargo run -- worker

rust-dev: ## Chạy song song cả vistocks-backend serve + worker bằng 1 lệnh
	@trap 'kill 0' INT TERM; \
	(cd backend && RUST_LOG=info RUST_LISTEN_ADDR=0.0.0.0:8800 cargo run -- serve) & \
	(cd backend && RUST_LOG=info cargo run -- worker) & \
	wait

cron-sync: ## Đồng bộ danh mục mã, giá daily và BCTC từ VCI bằng Pure Rust
	cd backend && RUST_LOG=info cargo run -- cron sync-symbols
	cd backend && RUST_LOG=info cargo run -- cron sync-daily
	cd backend && RUST_LOG=info cargo run -- cron sync-financials

frontend: ## Khởi chạy Frontend Vite/Nuxt dev server (port 5173)
	cd frontend && pnpm run dev

build-frontend: ## Build Frontend tĩnh
	cd frontend && pnpm run build

##@ Docker (Production)
docker-up: ## Khởi chạy hệ thống Production (backend, worker & frontend)
	docker compose up -d backend worker frontend

docker-build: ## Build lại Docker images và khởi chạy hệ thống Production
	docker compose up --build -d backend worker frontend

docker-down: ## Dừng và gỡ bỏ toàn bộ Docker containers
	docker compose down

docker-logs: ## Xem log các container thời gian thực
	docker compose logs -f

docker-ps: ## Xem trạng thái các containers đang chạy
	docker compose ps

docker-restart: ## Khởi động lại các container (backend, worker & frontend)
	docker compose restart backend worker frontend

##@ Cơ sở dữ liệu (SQLx)
db-migrate: ## Chạy SQLx migrations lên bản mới nhất
	cd backend && RUST_LOG=info cargo run -- migrate

db-seed: ## Seed dữ liệu superuser ban đầu (vistocks-backend seed)
	cd backend && RUST_LOG=info cargo run -- seed

##@ Kiểm tra chất lượng mã (Lint & Check)
lint: ## Kiểm tra Rust clippy và Frontend lint (biome)
	cd backend && cargo clippy --all-targets -- -D warnings
	cd frontend && pnpm run lint

format: ## Tự động định dạng mã nguồn (cargo fmt + biome format)
	cd backend && cargo fmt
	cd frontend && pnpm exec biome check --write app.vue nuxt.config.ts pages components composables layouts data

check: ## Chạy kiểm tra toàn diện: Rust clippy, cargo test, frontend lint
	@echo "$(YELLOW)Kiểm tra Rust clippy...$(RESET)"
	cd backend && cargo clippy --all-targets -- -D warnings
	@echo "$(YELLOW)Chạy Rust tests...$(RESET)"
	cd backend && cargo test
	@echo "$(YELLOW)Kiểm tra frontend...$(RESET)"
	cd frontend && pnpm run lint
	@echo "$(GREEN)Tất cả các bước kiểm tra đều thành công!$(RESET)"

prek: ## Chạy toàn bộ Git pre-commit hooks bằng prek
	uv run prek run --all-files

##@ Kiểm thử (Tests)
test: ## Chạy bộ kiểm thử Rust (cargo test)
	cd backend && cargo test

##@ Dọn dẹp
clean: ## Xoá các tệp tin rác macOS và cache
	find . -name ".DS_Store" -delete 2>/dev/null || true
	find . -name "._*" -delete 2>/dev/null || true
	@echo "$(GREEN)Đã dọn dẹp sạch sẽ!$(RESET)"
