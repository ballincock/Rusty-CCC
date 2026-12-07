#include "auth.hpp"
#include "modals.hpp"
#include "calc.hpp"
#include "db.hpp"
#include "imgui.h"
#include "imgui_impl_opengl3.h"
#include "imgui_impl_sdl2.h"
#include "reports.hpp"
#include "views.hpp"
#include <SDL.h>
#include <SDL_opengl.h>
#include <algorithm>
#include <cstdio>
#include <map>
#include <set>
#include <string>
#include <vector>

using namespace thermo;

static std::string format_mf_summary(const SupportVariant& v) {
    if (v.boxes.empty()) return "Standard Solid Support";
    std::map<double, int> m_cnt, f_cnt;
    for (const auto& b : v.boxes) {
        m_cnt[b.male_nom] += 2;
        f_cnt[b.female_len] += 2;
    }
    std::string out = "M: ";
    bool first = true;
    for (const auto& [len, cnt] : m_cnt) {
        if (!first) out += " + ";
        first = false;
        char buf[64];
        std::snprintf(buf, sizeof(buf), "%.1f\" (x%d)", len, cnt);
        out += buf;
    }
    out += "  |  F: ";
    first = true;
    for (const auto& [len, cnt] : f_cnt) {
        if (!first) out += " + ";
        first = false;
        char buf[64];
        std::snprintf(buf, sizeof(buf), "%.1f\" (x%d)", len, cnt);
        out += buf;
    }
    return out;
}

static int get_staged_count(const std::vector<NestedBed>& beds, int64_t job_id, int64_t piece_id) {
    int cnt = 0;
    for (const auto& b : beds) {
        for (const auto& p : b.placed) {
            if (p.job_id == job_id && p.piece_id == piece_id) ++cnt;
        }
    }
    return cnt;
}

int main(int, char**) {
    if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_TIMER) != 0) {
        std::fprintf(stderr, "SDL_Init Error: %s\n", SDL_GetError());
        return 1;
    }

    SDL_GL_SetAttribute(SDL_GL_CONTEXT_FLAGS, 0);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_PROFILE_MASK, SDL_GL_CONTEXT_PROFILE_CORE);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_MAJOR_VERSION, 3);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION, 3);
    SDL_GL_SetAttribute(SDL_GL_DOUBLEBUFFER, 1);

    SDL_Window* window = SDL_CreateWindow(
        "Thermo.CPP — Native Workshop Management & Nesting",
        SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
        1440, 900, SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE | SDL_WINDOW_ALLOW_HIGHDPI
    );
    SDL_GLContext gl_context = SDL_GL_CreateContext(window);
    SDL_GL_MakeCurrent(window, gl_context);
    SDL_GL_SetSwapInterval(1);

    IMGUI_CHECKVERSION();
    ImGui::CreateContext();
    ImGuiIO& io = ImGui::GetIO();
    io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;

    ImGui::StyleColorsDark();
    ImGuiStyle& style = ImGui::GetStyle();
    style.WindowRounding = 8.0f;
    style.ChildRounding = 6.0f;
    style.FrameRounding = 5.0f;
    style.PopupRounding = 6.0f;
    style.GrabRounding = 4.0f;
    style.WindowPadding = ImVec2(14.0f, 12.0f);
    style.FramePadding = ImVec2(8.0f, 5.0f);
    style.ItemSpacing = ImVec2(8.0f, 7.0f);
    style.Colors[ImGuiCol_WindowBg] = ImVec4(0.07f, 0.08f, 0.11f, 1.0f);
    style.Colors[ImGuiCol_ChildBg] = ImVec4(0.09f, 0.11f, 0.15f, 1.0f);
    style.Colors[ImGuiCol_PopupBg] = ImVec4(0.08f, 0.09f, 0.13f, 0.98f);
    style.Colors[ImGuiCol_Border] = ImVec4(0.22f, 0.25f, 0.33f, 0.85f);
    style.Colors[ImGuiCol_FrameBg] = ImVec4(0.12f, 0.14f, 0.20f, 1.0f);
    style.Colors[ImGuiCol_Header] = ImVec4(0.90f, 0.75f, 0.48f, 0.28f);
    style.Colors[ImGuiCol_HeaderHovered] = ImVec4(0.90f, 0.75f, 0.48f, 0.40f);
    style.Colors[ImGuiCol_Button] = ImVec4(0.15f, 0.18f, 0.25f, 1.0f);
    style.Colors[ImGuiCol_ButtonHovered] = ImVec4(0.90f, 0.75f, 0.48f, 0.32f);
    style.Colors[ImGuiCol_ButtonActive] = ImVec4(0.90f, 0.75f, 0.48f, 0.48f);

    ImGui_ImplSDL2_InitForOpenGL(window, gl_context);
    ImGui_ImplOpenGL3_Init("#version 330");

    ThermoStore store;
    AuthUiSession auth;
    auth.refresh_captcha();
    AppUiState ui;
    if (load_store_db(ui.db_path, store)) {
        ui.status_msg = "Loaded database: " + std::to_string(store.jobs.size()) + " jobs";
        for (const auto& j : store.jobs) {
            if (j.is_open()) {
                ui.selected_job_id = j.id;
                ui.hinge_job_id = j.id;
                break;
            }
        }
    } else {
        ui.status_msg = "Warning: Could not open " + ui.db_path;
    }

    std::vector<NestedBed> beds(1);
    beds[0].num = 1;
    std::string locked_color;
    std::set<int64_t> selected_nest_jobs;
    if (ui.selected_job_id > 0) selected_nest_jobs.insert(ui.selected_job_id);

    std::string dragging_id;
    int dragging_bed = -1;
    ImVec2 drag_offset(0, 0);
        bool running = true;
    while (running) {
        SDL_Event event;
        while (SDL_PollEvent(&event)) {
            ImGui_ImplSDL2_ProcessEvent(&event);
            if (event.type == SDL_QUIT) running = false;
            if (event.type == SDL_WINDOWEVENT && event.window.event == SDL_WINDOWEVENT_CLOSE &&
                event.window.windowID == SDL_GetWindowID(window)) running = false;
        }

        ImGui_ImplOpenGL3_NewFrame();
        ImGui_ImplSDL2_NewFrame();
        ImGui::NewFrame();

        if (!auth.authenticated) {
            render_auth_gate(store, ui.db_path, auth);
        } else {
            ui.current_user = auth.username;
            ImGui::SetNextWindowPos(ImVec2(0, 0));
            ImGui::SetNextWindowSize(io.DisplaySize);
            ImGui::Begin("ThermoMain", nullptr, ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoMove);

            ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "THERMO.CPP");
            ImGui::SameLine();
            ImGui::TextDisabled("[%s]", auth.username.c_str());
            ImGui::SameLine();
            if (ImGui::SmallButton("Sign Out")) {
                auth.authenticated = false;
                auth.refresh_captcha();
            }
            const char* tabs[] = {"Jobs", "Base Support Nesting", "Hinge Drills", "Inventory", "Analytics", "Shop Chat"};
        for (int t = 0; t < 6; ++t) {
            ImGui::SameLine();
            bool active = (ui.active_tab == t);
            if (active) ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.89f, 0.75f, 0.48f, 0.35f));
            if (ImGui::Button(tabs[t])) ui.active_tab = t;
            if (active) ImGui::PopStyleColor();
        }
        ImGui::SameLine();
        if (ImGui::Button("Reload DB")) {
            if (load_store_db(ui.db_path, store)) ui.status_msg = "Database reloaded.";
        }
        if (!ui.status_msg.empty()) {
            ImGui::SameLine();
            ImGui::TextColored(ImVec4(0.49f, 0.83f, 0.99f, 1.0f), " | %s", ui.status_msg.c_str());
        }
        ImGui::Separator();

        if (ui.active_tab == 0) {
            render_jobs_tab(store, ui);
        } else if (ui.active_tab == 2) {
            render_hinge_tab(store, ui);
        } else if (ui.active_tab == 3) {
            render_inventory_tab(store, ui);
        } else if (ui.active_tab == 4) {
            render_analytics_tab(store);
        } else if (ui.active_tab == 5) {
            render_chat_tab(store, ui);
        } else {
            // TAB 1: Multi-Job Base Support Nesting
            ImGui::Columns(2, "NestCols", true);
            ImGui::SetColumnWidth(0, 340.0f);

            ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "1. SELECT JOBS FOR AUTO-NEST");
            if (ImGui::SmallButton("Select All Open")) {
                for (const auto& j : store.jobs) if (j.is_open()) selected_nest_jobs.insert(j.id);
            }
            ImGui::SameLine();
            if (ImGui::SmallButton("Clear Selection")) selected_nest_jobs.clear();

            ImGui::BeginChild("JobPickList", ImVec2(0, 170), true);
            for (const auto& j : store.jobs) {
                if (!j.is_open()) continue;
                bool checked = selected_nest_jobs.count(j.id) > 0;
                if (ImGui::Checkbox(("##chk" + std::to_string(j.id)).c_str(), &checked)) {
                    if (checked) selected_nest_jobs.insert(j.id);
                    else selected_nest_jobs.erase(j.id);
                }
                ImGui::SameLine();
                bool focused = (ui.selected_job_id == j.id);
                if (ImGui::Selectable(("#" + j.job_number + " — " + j.job_name + "##sel" + std::to_string(j.id)).c_str(), focused)) {
                    ui.selected_job_id = j.id;
                    selected_nest_jobs.insert(j.id);
                }
            }
            ImGui::EndChild();

            if (ImGui::Button(("Auto-Nest Selected (" + std::to_string(selected_nest_jobs.size()) + " Jobs)").c_str(), ImVec2(-1, 30))) {
                std::vector<AutoNestCandidate> cands;
                for (const auto& j : store.jobs) {
                    if (!j.is_open() || !selected_nest_jobs.count(j.id)) continue;
                    for (const auto& p : j.pieces) {
                        std::string clow = p.color;
                        std::transform(clow.begin(), clow.end(), clow.begin(), ::tolower);
                        if (clow.find("paint") != std::string::npos || clow.find("raw mdf") != std::string::npos) continue;
                        int rem = static_cast<int>(p.quantity - p.completed_qty) - get_staged_count(beds, j.id, p.id);
                        if (rem <= 0) continue;
                        bool vh = p.wood_grain && p.is_hamper && p.vertical_grain;
                        double sw = sup_span(vh ? p.width : p.height);
                        double sh = sup_span(vh ? p.height : p.width);
                        cands.push_back({static_cast<int>(j.id), j.job_number, static_cast<int>(p.id), p.color, sw, sh, rem, p.wood_grain, p.vertical_grain});
                    }
                }
                int placed = auto_nest_tables(beds, locked_color, cands);
                ui.status_msg = "Auto-nested " + std::to_string(placed) + " piece(s) across " + std::to_string(beds.size()) + " table(s).";
            }

            ImGui::Spacing();
            ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "2. FOCUSED JOB PIECES");
            ImGui::BeginChild("PiecePickList", ImVec2(0, 0), true);
            auto jit = std::find_if(store.jobs.begin(), store.jobs.end(), [&](const JobRecord& j) { return j.id == ui.selected_job_id; });
            if (jit != store.jobs.end()) {
                for (const auto& p : jit->pieces) {
                    int rem = static_cast<int>(p.quantity - p.completed_qty) - get_staged_count(beds, jit->id, p.id);
                    bool vh = p.wood_grain && p.is_hamper && p.vertical_grain;
                    double sw = sup_span(vh ? p.width : p.height);
                    double sh = sup_span(vh ? p.height : p.width);
                    bool color_ok = locked_color.empty() || locked_color == p.color;
                    ImGui::BeginDisabled(rem <= 0 || !color_ok);
                    char btn_lbl[160];
                    std::snprintf(btn_lbl, sizeof(btn_lbl), "(%d left) %.2f\"x%.2f\" -> Sup %.1f\"x%.1f\" [%s]##pc%lld",
                                  rem, p.width, p.height, sw, sh, p.color.c_str(), (long long)p.id);
                    if (ImGui::Button(btn_lbl, ImVec2(-1, 0))) {
                        static int manual_seq = 5000;
                        bool placed_ok = false;
                        for (auto& b : beds) {
                            double px = 2.0, py = 2.0;
                            if (find_bed_spot(b.placed, sw, sh, px, py)) {
                                b.placed.push_back({"man_" + std::to_string(++manual_seq), static_cast<int>(jit->id), jit->job_number, static_cast<int>(p.id), p.color, p.wood_grain, p.vertical_grain, px, py, sw, sh, generate_variants(sw, sh), 0, false});
                                placed_ok = true;
                                break;
                            }
                        }
                        if (!placed_ok) {
                            NestedBed nb{static_cast<int>(beds.size()) + 1, {}};
                            nb.placed.push_back({"man_" + std::to_string(++manual_seq), static_cast<int>(jit->id), jit->job_number, static_cast<int>(p.id), p.color, p.wood_grain, p.vertical_grain, 2.0, 2.0, sw, sh, generate_variants(sw, sh), 0, false});
                            beds.push_back(std::move(nb));
                        }
                        locked_color = p.color;
                    }
                    ImGui::EndDisabled();
                }
            }
            ImGui::EndChild();
            ImGui::NextColumn();
            ImGui::Text("Roll Lock: %s", locked_color.empty() ? "Unlocked (Any Color)" : locked_color.c_str());
            ImGui::SameLine();
            if (ImGui::Button("Clear All Tables")) {
                beds.clear();
                beds.push_back({1, {}});
                locked_color.clear();
                ui.status_msg = "Cleared all tables.";
            }
            ImGui::SameLine();
            if (ImGui::Button("Export Cutlist CSV")) {
                if (export_cutlist_csv("base_support_cutlist.csv", beds)) {
                    ui.status_msg = "Exported base_support_cutlist.csv";
                }
            }

            ImGui::BeginChild("BedsScroll", ImVec2(0, 0), false);
            constexpr float SCALE = 8.5f;
            constexpr float BED_W = 100.0f, BED_H = 46.0f, BORDER = 2.0f;
            ImVec2 mouse = ImGui::GetMousePos();

            for (size_t bi = 0; bi < beds.size(); ++bi) {
                ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "Table #%d (%zu pieces)", beds[bi].num, beds[bi].placed.size());
                ImGui::SameLine();
                if (ImGui::SmallButton(("Run This Table##run" + std::to_string(bi)).c_str()) && !beds[bi].placed.empty()) {
                    ui.status_msg = run_table_and_persist(ui.db_path, store, beds[bi], auth.username);
                    beds.erase(beds.begin() + bi);
                    if (beds.empty()) {
                        beds.push_back({1, {}});
                        locked_color.clear();
                    } else {
                        for (size_t k = 0; k < beds.size(); ++k) beds[k].num = static_cast<int>(k) + 1;
                    }
                    break;
                }
                ImVec2 origin = ImGui::GetCursorScreenPos();
                ImVec2 bed_sz(BED_W * SCALE, BED_H * SCALE);
                ImDrawList* dl = ImGui::GetWindowDrawList();

                dl->AddRectFilled(origin, ImVec2(origin.x + bed_sz.x, origin.y + bed_sz.y), IM_COL32(18, 21, 29, 255));
                for (int gx = 0; gx <= 100; ++gx)
                    dl->AddLine(ImVec2(origin.x + gx * SCALE, origin.y), ImVec2(origin.x + gx * SCALE, origin.y + bed_sz.y), IM_COL32(255, 255, 255, 14));
                for (int gy = 0; gy <= 46; ++gy)
                    dl->AddLine(ImVec2(origin.x, origin.y + gy * SCALE), ImVec2(origin.x + bed_sz.x, origin.y + gy * SCALE), IM_COL32(255, 255, 255, 14));
                dl->AddRect(origin, ImVec2(origin.x + bed_sz.x, origin.y + bed_sz.y), IM_COL32(229, 192, 123, 255), 0.0f, 0, 2.0f);
                dl->AddRect(ImVec2(origin.x + BORDER * SCALE, origin.y + BORDER * SCALE), ImVec2(origin.x + (BED_W - BORDER) * SCALE, origin.y + (BED_H - BORDER) * SCALE), IM_COL32(229, 192, 123, 85));

                ImGui::InvisibleButton(("BedCanvas" + std::to_string(bi)).c_str(), bed_sz);

                for (size_t pi = 0; pi < beds[bi].placed.size(); ++pi) {
                    auto& p = beds[bi].placed[pi];
                    ImVec2 p0(origin.x + static_cast<float>(p.x) * SCALE, origin.y + static_cast<float>(p.y) * SCALE);
                    ImVec2 p1(p0.x + static_cast<float>(p.w) * SCALE, p0.y + static_cast<float>(p.h) * SCALE);
                    dl->AddRectFilled(p0, p1, IM_COL32(24, 28, 38, 235));

                    if (!p.variants.empty()) {
                        const auto& v = p.variants[p.variant_idx % p.variants.size()];
                        bool is_rot = (std::abs(p.w - v.h) < 0.01 && std::abs(p.h - v.w) < 0.01 && v.w != v.h);
                        float rail_px = 2.75f * SCALE;
                        for (const auto& b : v.boxes) {
                            double bw = v.f_along_h ? b.male_nom : b.female_len;
                            double bh = v.f_along_h ? b.female_len : b.male_nom;
                            float rx = static_cast<float>(is_rot ? b.y : b.x);
                            float ry = static_cast<float>(is_rot ? b.x : b.y);
                            float rw = static_cast<float>(is_rot ? bh : bw);
                            float rh = static_cast<float>(is_rot ? bw : bh);
                            bool f_vert = is_rot ? !v.f_along_h : v.f_along_h;
                            ImVec2 b0(p0.x + rx * SCALE, p0.y + ry * SCALE);
                            ImVec2 b1(b0.x + rw * SCALE, b0.y + rh * SCALE);
                            dl->AddRect(b0, b1, IM_COL32(255, 255, 255, 45));
                            if (f_vert) {
                                dl->AddRectFilled(b0, ImVec2(b0.x + rail_px, b1.y), IM_COL32(56, 189, 248, 95));
                                dl->AddRect(b0, ImVec2(b0.x + rail_px, b1.y), IM_COL32(56, 189, 248, 210));
                                dl->AddRectFilled(ImVec2(b1.x - rail_px, b0.y), b1, IM_COL32(56, 189, 248, 95));
                                dl->AddRect(ImVec2(b1.x - rail_px, b0.y), b1, IM_COL32(56, 189, 248, 210));
                                dl->AddRectFilled(ImVec2(b0.x + rail_px, b0.y), ImVec2(b1.x - rail_px, b0.y + rail_px), IM_COL32(245, 158, 11, 95));
                                dl->AddRect(ImVec2(b0.x + rail_px, b0.y), ImVec2(b1.x - rail_px, b0.y + rail_px), IM_COL32(251, 191, 36, 210));
                                dl->AddRectFilled(ImVec2(b0.x + rail_px, b1.y - rail_px), ImVec2(b1.x - rail_px, b1.y), IM_COL32(245, 158, 11, 95));
                                dl->AddRect(ImVec2(b0.x + rail_px, b1.y - rail_px), ImVec2(b1.x - rail_px, b1.y), IM_COL32(251, 191, 36, 210));
                            } else {
                                dl->AddRectFilled(b0, ImVec2(b1.x, b0.y + rail_px), IM_COL32(56, 189, 248, 95));
                                dl->AddRect(b0, ImVec2(b1.x, b0.y + rail_px), IM_COL32(56, 189, 248, 210));
                                dl->AddRectFilled(ImVec2(b0.x, b1.y - rail_px), b1, IM_COL32(56, 189, 248, 95));
                                dl->AddRect(ImVec2(b0.x, b1.y - rail_px), b1, IM_COL32(56, 189, 248, 210));
                                dl->AddRectFilled(ImVec2(b0.x, b0.y + rail_px), ImVec2(b0.x + rail_px, b1.y - rail_px), IM_COL32(245, 158, 11, 95));
                                dl->AddRect(ImVec2(b0.x, b0.y + rail_px), ImVec2(b0.x + rail_px, b1.y - rail_px), IM_COL32(251, 191, 36, 210));
                                dl->AddRectFilled(ImVec2(b1.x - rail_px, b0.y + rail_px), ImVec2(b1.x, b1.y - rail_px), IM_COL32(245, 158, 11, 95));
                                dl->AddRect(ImVec2(b1.x - rail_px, b0.y + rail_px), ImVec2(b1.x, b1.y - rail_px), IM_COL32(251, 191, 36, 210));
                            }
                        }
                    }

                    dl->AddRect(p0, p1, IM_COL32(229, 192, 123, 255), 0.0f, 0, 1.5f);
                    char lbl[96];
                    std::snprintf(lbl, sizeof(lbl), "#%s  %.1f\"x%.1f\"", p.job_num.c_str(), p.w, p.h);
                    dl->AddText(ImVec2(p0.x + 5, p0.y + 4), IM_COL32(255, 255, 255, 255), lbl);

                    bool hovered = (mouse.x >= p0.x && mouse.x <= p1.x && mouse.y >= p0.y && mouse.y <= p1.y);
                    if (hovered) {
                        if (ImGui::IsMouseClicked(ImGuiMouseButton_Left)) {
                            dragging_id = p.id;
                            dragging_bed = static_cast<int>(bi);
                            drag_offset = ImVec2(mouse.x - p0.x, mouse.y - p0.y);
                        }
                        if (ImGui::IsMouseClicked(ImGuiMouseButton_Right) && p.variants.size() > 1) {
                            p.variant_idx = (p.variant_idx + 1) % p.variants.size();
                        }
                        // Rotate 90 degrees with R key
                        if (ImGui::IsKeyPressed(ImGuiKey_R)) {
                            bool can_rot = !p.grain || p.vgrain;
                            if (!can_rot) {
                                ui.status_msg = "Grain locked on this piece (cannot rotate 90 deg).";
                            } else if (bed_spot_valid(beds[bi].placed, p.x, p.y, p.h, p.w, p.id)) {
                                std::swap(p.w, p.h);
                                p.rotated = !p.rotated;
                                ui.status_msg = "Rotated piece 90 degrees.";
                            } else {
                                ui.status_msg = "Not enough room to rotate piece here.";
                            }
                        }
                        // Delete piece from bed with Middle-click or Delete/Backspace key
                        if (ImGui::IsMouseClicked(ImGuiMouseButton_Middle) ||
                            ImGui::IsKeyPressed(ImGuiKey_Delete) ||
                            ImGui::IsKeyPressed(ImGuiKey_Backspace)) {
                            if (dragging_id == p.id) {
                                dragging_id.clear();
                                dragging_bed = -1;
                            }
                            beds[bi].placed.erase(beds[bi].placed.begin() + pi);
                            if (beds.size() > 1 && beds[bi].placed.empty()) {
                                beds.erase(beds.begin() + bi);
                                for (size_t k = 0; k < beds.size(); ++k) beds[k].num = static_cast<int>(k) + 1;
                            }
                            bool any_left = false;
                            for (const auto& b : beds) if (!b.placed.empty()) any_left = true;
                            if (!any_left) locked_color.clear();
                            ui.status_msg = "Removed piece from table.";
                            break;
                        }

                        ImGui::BeginTooltip();
                        ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "#%s  Support %.1f\" x %.1f\" [%s]", p.job_num.c_str(), p.w, p.h, p.color.c_str());
                        if (!p.variants.empty()) {
                            const auto& v = p.variants[p.variant_idx % p.variants.size()];
                            ImGui::TextColored(ImVec4(0.49f, 0.83f, 0.99f, 1.0f), "%s", format_mf_summary(v).c_str());
                            ImGui::TextDisabled("Layout %zu / %zu", p.variant_idx + 1, p.variants.size());
                        }
                        ImGui::TextDisabled("Left-drag: Move | Right-click: Split | R: Rotate 90° | Mid-click / Del: Remove");
                        ImGui::EndTooltip();
                    }

                    if (dragging_id == p.id && dragging_bed == static_cast<int>(bi)) {
                        if (ImGui::IsMouseDown(ImGuiMouseButton_Left)) {
                            double nx = std::round(((mouse.x - drag_offset.x - origin.x) / SCALE) * 4.0) / 4.0;
                            double ny = std::round(((mouse.y - drag_offset.y - origin.y) / SCALE) * 4.0) / 4.0;
                            if (bed_spot_valid(beds[bi].placed, nx, ny, p.w, p.h, p.id)) {
                                p.x = nx;
                                p.y = ny;
                            }
                        } else {
                            dragging_id.clear();
                            dragging_bed = -1;
                        }
                    }
                }
                ImGui::Spacing();
            }
            ImGui::EndChild();
            ImGui::Columns(1);
        }
        render_job_and_inv_modals(store, ui.db_path, ui.modals, ui.status_msg);

        ImGui::End();

    }

    ImGui::Render();
    glViewport(0, 0, static_cast<int>(io.DisplaySize.x), static_cast<int>(io.DisplaySize.y));
    glClearColor(0.05f, 0.06f, 0.08f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    ImGui_ImplOpenGL3_RenderDrawData(ImGui::GetDrawData());
    SDL_GL_SwapWindow(window);
    }

    ImGui_ImplOpenGL3_Shutdown();
    ImGui_ImplSDL2_Shutdown();
    ImGui::DestroyContext();
    SDL_GL_DeleteContext(gl_context);
    SDL_DestroyWindow(window);
    SDL_Quit();
    return 0;
}
