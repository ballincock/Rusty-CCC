#pragma once
#include "db.hpp"
#include "modals.hpp"
#include "imgui.h"
#include "reports.hpp"
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <map>
#include <string>

namespace thermo {

struct AppUiState {
    std::string db_path = "/home/zach/projects/thermo_rs/thermo_rs.db";
    std::string current_user = "zach";
    std::string status_msg;
    int active_tab = 1; // 0=Jobs, 1=Nesting, 2=Hinge, 3=Inventory, 4=Analytics, 5=Chat
    int64_t selected_job_id = 0;
    int64_t hinge_job_id = 0;
    float handle_mm = 128.0f;
    char inv_filter[128] = "";
    char chat_input[512] = "";
    ModalEditorState modals;
};

inline std::string current_timestamp_str() {
    std::time_t now = std::time(nullptr);
    char buf[32];
    std::strftime(buf, sizeof(buf), "%Y-%m-%d %H:%M", std::localtime(&now));
    return buf;
}

inline void render_jobs_tab(ThermoStore& st, AppUiState& ui) {
    ImGui::Columns(2, "JobsCols", true);
    ImGui::SetColumnWidth(0, 320.0f);

    ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "OPEN & RECENT JOBS");
    if (ImGui::Button("+ New Job", ImVec2(-1, 28))) {
        begin_new_job_modal(ui.modals);
    }
    ImGui::Separator();

    for (auto& j : st.jobs) {
        bool selected = (ui.selected_job_id == j.id);
        std::string label = "#" + j.job_number + " — " + j.job_name + " [" + j.status + "]##job" + std::to_string(j.id);
        if (ImGui::Selectable(label.c_str(), selected)) {
            ui.selected_job_id = j.id;
        }
    }

    ImGui::NextColumn();
    auto it = std::find_if(st.jobs.begin(), st.jobs.end(), [&](const JobRecord& j) { return j.id == ui.selected_job_id; });
    if (it == st.jobs.end() && !st.jobs.empty()) {
        it = st.jobs.begin();
        ui.selected_job_id = it->id;
    }

    if (it != st.jobs.end()) {
        JobRecord& job = *it;
        ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "Job #%s: %s", job.job_number.c_str(), job.job_name.c_str());
        ImGui::Text("Status: %s  |  Install: %s  |  Quote: $%.2f", job.status.c_str(), job.installation_date.c_str(), job.quote_price);

        if (ImGui::Button("Mark Active")) { job.status = "active"; save_store_db(ui.db_path, st); }
        ImGui::SameLine();
        if (ImGui::Button("Mark Rework")) { job.status = "rework_required"; save_store_db(ui.db_path, st); }
        ImGui::SameLine();
        if (ImGui::Button("Mark Completed")) { job.status = "completed"; save_store_db(ui.db_path, st); }
        ImGui::SameLine();
        if (ImGui::Button("Edit Job & Pieces")) {
            begin_edit_job_modal(ui.modals, job);
        }

        ImGui::Spacing();
        if (ImGui::BeginTable("JobPiecesTbl", 7, ImGuiTableFlags_Borders | ImGuiTableFlags_RowBg | ImGuiTableFlags_SizingStretchProp)) {
            ImGui::TableSetupColumn("W\"");
            ImGui::TableSetupColumn("H\"");
            ImGui::TableSetupColumn("Done / Qty");
            ImGui::TableSetupColumn("Color");
            ImGui::TableSetupColumn("Type");
            ImGui::TableSetupColumn("Flags");
            ImGui::TableSetupColumn("Adjust");
            ImGui::TableHeadersRow();

            for (auto& p : job.pieces) {
                ImGui::TableNextRow();
                ImGui::TableNextColumn(); ImGui::Text("%.3f", p.width);
                ImGui::TableNextColumn(); ImGui::Text("%.3f", p.height);
                ImGui::TableNextColumn(); ImGui::Text("%lld / %lld", (long long)p.completed_qty, (long long)p.quantity);
                ImGui::TableNextColumn(); ImGui::TextUnformatted(p.color.c_str());
                ImGui::TableNextColumn(); ImGui::TextUnformatted(p.part_type.c_str());
                ImGui::TableNextColumn();
                std::string flags;
                if (p.is_slab) flags += "Slab ";
                if (p.is_drawer) flags += "Drawer ";
                if (p.is_hamper) flags += "Hamper ";
                if (p.wood_grain) flags += p.vertical_grain ? "V-Grain " : "Grain ";
                ImGui::TextUnformatted(flags.c_str());

                ImGui::TableNextColumn();
                ImGui::PushID(static_cast<int>(p.id));
                if (ImGui::SmallButton("+1 Done") && p.completed_qty < p.quantity) {
                    p.completed_qty++;
                    save_store_db(ui.db_path, st);
                }
                ImGui::SameLine();
                if (ImGui::SmallButton("-1") && p.completed_qty > 0) {
                    p.completed_qty--;
                    save_store_db(ui.db_path, st);
                }
                ImGui::PopID();
            }
            ImGui::EndTable();
        }
    } else {
        ImGui::TextDisabled("No jobs loaded from database. Click '+ New Job' to create one.");
    }
    ImGui::Columns(1);
}

inline void render_hinge_tab(ThermoStore& st, AppUiState& ui) {
    ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "DRAWER & HINGE BORING REPORT");
    ImGui::SetNextItemWidth(110);
    ImGui::InputFloat("Handle Center-to-Center (mm)", &ui.handle_mm, 1.0f, 16.0f, "%.1f");
    ImGui::SameLine();
    if (ImGui::Button("96 mm")) ui.handle_mm = 96.0f;
    ImGui::SameLine();
    if (ImGui::Button("128 mm")) ui.handle_mm = 128.0f;
    ImGui::SameLine();
    if (ImGui::Button("160 mm")) ui.handle_mm = 160.0f;

    ImGui::Separator();
    for (const auto& j : st.jobs) {
        if (!j.is_open()) continue;
        bool sel = (ui.hinge_job_id == j.id);
        std::string lbl = "#" + j.job_number + " (" + j.job_name + ")##hinge" + std::to_string(j.id);
        if (ImGui::Selectable(lbl.c_str(), sel, 0, ImVec2(260, 0))) ui.hinge_job_id = j.id;
        ImGui::SameLine();
    }
    ImGui::NewLine();
    ImGui::Spacing();

    auto it = std::find_if(st.jobs.begin(), st.jobs.end(), [&](const JobRecord& j) { return j.id == ui.hinge_job_id; });
    if (it != st.jobs.end()) {
        if (ImGui::Button("Export Hinge Report CSV")) {
            std::string file = "hinge_report_" + it->job_number + ".csv";
            if (export_hinge_csv(file, *it, ui.handle_mm)) {
                ui.status_msg = "Exported " + file;
            }
        }
        auto rows = compute_drawer_drills(*it, ui.handle_mm);
        if (ImGui::BeginTable("HingeTbl", 7, ImGuiTableFlags_Borders | ImGuiTableFlags_RowBg)) {
            ImGui::TableSetupColumn("Drawer W\"");
            ImGui::TableSetupColumn("Drawer H\"");
            ImGui::TableSetupColumn("Qty");
            ImGui::TableSetupColumn("Fits");
            ImGui::TableSetupColumn("Edge Offset X");
            ImGui::TableSetupColumn("Center Y");
            ImGui::TableSetupColumn("Hole 1 / Hole 2");
            ImGui::TableHeadersRow();

            for (const auto& r : rows) {
                ImGui::TableNextRow();
                ImGui::TableNextColumn(); ImGui::Text("%.3f\"", r.width);
                ImGui::TableNextColumn(); ImGui::Text("%.3f\"", r.height);
                ImGui::TableNextColumn(); ImGui::Text("%lld", (long long)r.quantity);
                ImGui::TableNextColumn();
                ImGui::TextColored(r.fits ? ImVec4(0.3f, 0.9f, 0.5f, 1.0f) : ImVec4(1.0f, 0.4f, 0.4f, 1.0f), r.fits ? "YES" : "TOO NARROW");
                ImGui::TableNextColumn(); ImGui::TextUnformatted(r.edge_offset_x.c_str());
                ImGui::TableNextColumn(); ImGui::TextUnformatted(r.center_y.c_str());
                ImGui::TableNextColumn(); ImGui::Text("%s  |  %s", r.hole_1.c_str(), r.hole_2.c_str());
            }
            ImGui::EndTable();
        }
    }
}

inline void render_inventory_tab(ThermoStore& st, AppUiState& ui) {
    ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "SHOP INVENTORY MANAGEMENT");
    ImGui::SetNextItemWidth(240);
    ImGui::InputTextWithHint("##InvSearch", "Filter by name or category...", ui.inv_filter, sizeof(ui.inv_filter));

    double total_val = 0.0;
    for (const auto& iv : st.inventory) total_val += iv.quantity * iv.unit_cost;
    ImGui::SameLine();
    ImGui::TextColored(ImVec4(0.49f, 0.83f, 0.99f, 1.0f), "Total Stock Value: $%.2f", total_val);
    ImGui::SameLine();
    if (ImGui::Button("+ Add Inventory Item")) {
        ui.modals.open_inv_modal = true;
    }

    ImGui::Separator();
    if (ImGui::BeginTable("InvTbl", 6, ImGuiTableFlags_Borders | ImGuiTableFlags_RowBg | ImGuiTableFlags_SizingStretchProp)) {
        ImGui::TableSetupColumn("Item Name");
        ImGui::TableSetupColumn("Category");
        ImGui::TableSetupColumn("Qty on Hand");
        ImGui::TableSetupColumn("Min Alert");
        ImGui::TableSetupColumn("Unit Cost");
        ImGui::TableSetupColumn("Quick Adjust");
        ImGui::TableHeadersRow();

        std::string f_low = ui.inv_filter;
        std::transform(f_low.begin(), f_low.end(), f_low.begin(), ::tolower);

        for (auto& iv : st.inventory) {
            if (!f_low.empty()) {
                std::string hay = iv.name + " " + iv.category;
                std::transform(hay.begin(), hay.end(), hay.begin(), ::tolower);
                if (hay.find(f_low) == std::string::npos) continue;
            }
            bool low = iv.quantity <= iv.min_threshold;
            ImGui::TableNextRow();
            ImGui::TableNextColumn();
            if (low) ImGui::TextColored(ImVec4(1.0f, 0.45f, 0.55f, 1.0f), "[LOW] %s", iv.name.c_str());
            else ImGui::TextUnformatted(iv.name.c_str());

            ImGui::TableNextColumn(); ImGui::TextUnformatted(iv.category.c_str());
            ImGui::TableNextColumn(); ImGui::Text("%.2f %s", iv.quantity, iv.unit.c_str());
            ImGui::TableNextColumn(); ImGui::Text("%.2f", iv.min_threshold);
            ImGui::TableNextColumn(); ImGui::Text("$%.2f", iv.unit_cost);
            ImGui::TableNextColumn();
            ImGui::PushID(static_cast<int>(iv.id));
            if (ImGui::SmallButton("-1")) {
                iv.quantity = std::max(0.0, iv.quantity - 1.0);
                iv.updated_at = current_timestamp_str();
                save_store_db(ui.db_path, st);
            }
            ImGui::SameLine();
            if (ImGui::SmallButton("+1")) {
                iv.quantity += 1.0;
                iv.updated_at = current_timestamp_str();
                save_store_db(ui.db_path, st);
            }
            ImGui::PopID();
        }
        ImGui::EndTable();
    }
}

inline void render_analytics_tab(const ThermoStore& st) {
    ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "PRODUCTION & QUALITY ANALYTICS");
    ImGui::Separator();

    int total_jobs = static_cast<int>(st.jobs.size());
    int rework_jobs = 0;
    double total_quote = 0.0;
    for (const auto& j : st.jobs) {
        total_quote += j.quote_price;
        if (j.status == "rework_required") rework_jobs++;
    }

    double total_sqft = 0.0, total_mat_cost = 0.0;
    int64_t total_tables = 0, total_pcs = 0;
    std::map<std::string, double> sqft_by_color;
    for (const auto& rl : st.run_logs) {
        total_sqft += rl.sq_ft;
        total_mat_cost += rl.material_cost;
        total_tables += rl.tables_count;
        total_pcs += rl.pieces_count;
        sqft_by_color[rl.color] += rl.sq_ft;
    }

    float ftr_ratio = total_jobs > 0 ? static_cast<float>(total_jobs - rework_jobs) / static_cast<float>(total_jobs) : 1.0f;
    ImGui::Text("Total Jobs: %d  |  Active Rework: %d  |  First-Time-Right Rate: %.1f%%", total_jobs, rework_jobs, ftr_ratio * 100.0f);
    ImGui::ProgressBar(ftr_ratio, ImVec2(420, 18));

    ImGui::Spacing();
    ImGui::Text("Tables Pressed: %lld  |  Pieces Pressed: %lld  |  Total Sq Ft: %.1f", (long long)total_tables, (long long)total_pcs, total_sqft);
    ImGui::Text("Quoted Revenue: $%.2f  |  Logged Material Cost: $%.2f", total_quote, total_mat_cost);

    ImGui::Spacing();
    ImGui::TextColored(ImVec4(0.49f, 0.83f, 0.99f, 1.0f), "THERMOFOIL USAGE BY COLOR (SQ FT)");
    for (const auto& [col, sf] : sqft_by_color) {
        float frac = total_sqft > 0.0 ? static_cast<float>(sf / total_sqft) : 0.0f;
        ImGui::Text("%-24s : %.1f sq ft (%.1f%%)", col.c_str(), sf, frac * 100.0f);
        ImGui::SameLine();
        ImGui::ProgressBar(frac, ImVec2(260, 14), "");
    }
}

inline void render_chat_tab(ThermoStore& st, AppUiState& ui) {
    ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "SHOP FLOOR CHAT");
    ImGui::Separator();

    ImGui::BeginChild("ChatScroll", ImVec2(0, -40), true);
    for (const auto& m : st.chat) {
        ImGui::TextColored(ImVec4(0.49f, 0.83f, 0.99f, 1.0f), "[%s] %s:", m.created_at.c_str(), m.username.c_str());
        ImGui::SameLine();
        ImGui::TextWrapped("%s", m.message.c_str());
    }
    if (ImGui::GetScrollY() >= ImGui::GetScrollMaxY()) ImGui::SetScrollHereY(1.0f);
    ImGui::EndChild();

    ImGui::SetNextItemWidth(-90);
    bool send = ImGui::InputText("##ChatMsg", ui.chat_input, sizeof(ui.chat_input), ImGuiInputTextFlags_EnterReturnsTrue);
    ImGui::SameLine();
    if ((ImGui::Button("Send", ImVec2(80, 0)) || send) && std::strlen(ui.chat_input) > 0) {
        st.chat.push_back({
            st.next_id++, ui.current_user, "ALL", ui.chat_input, current_timestamp_str(), {ui.current_user}
        });
        ui.chat_input[0] = '\0';
        save_store_db(ui.db_path, st);
    }
}

} 
