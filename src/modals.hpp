#pragma once
#include "db.hpp"
#include "imgui.h"
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <string>
#include <vector>

namespace thermo {

struct JobPieceDraft {
    int64_t id = 0;
    float width = 18.0f;
    float height = 24.0f;
    int quantity = 1;
    int completed_qty = 0;
    char color[64] = "White";
    int part_type_idx = 0; // 0=Door, 1=Drawer, 2=Hamper
    bool is_slab = false;
    bool wood_grain = false;
    bool vertical_grain = false;
};

struct ModalEditorState {
    bool open_job_modal = false;
    int64_t editing_job_id = 0;
    char job_name[128] = "";
    char job_number[64] = "";
    char install_date[32] = "";
    char thermo_date[32] = "";
    float quote_price = 0.0f;
    bool paintable_mdf = false;
    bool color_verified = false;
    std::vector<JobPieceDraft> piece_drafts;

    bool open_inv_modal = false;
    char inv_name[128] = "";
    char inv_cat[64] = "Thermofoil Rolls";
    float inv_qty = 1.0f;
    char inv_unit[32] = "rolls";
    float inv_min = 1.0f;
    float inv_cost = 0.0f;
    char inv_notes[256] = "";
};

inline void begin_new_job_modal(ModalEditorState& m) {
    m.open_job_modal = true;
    m.editing_job_id = 0;
    m.job_name[0] = '\0';
    m.job_number[0] = '\0';
    m.install_date[0] = '\0';
    m.thermo_date[0] = '\0';
    m.quote_price = 0.0f;
    m.paintable_mdf = false;
    m.color_verified = false;
    m.piece_drafts.clear();
    m.piece_drafts.push_back(JobPieceDraft{});
}

inline void begin_edit_job_modal(ModalEditorState& m, const JobRecord& j) {
    m.open_job_modal = true;
    m.editing_job_id = j.id;
    std::snprintf(m.job_name, sizeof(m.job_name), "%s", j.job_name.c_str());
    std::snprintf(m.job_number, sizeof(m.job_number), "%s", j.job_number.c_str());
    std::snprintf(m.install_date, sizeof(m.install_date), "%s", j.installation_date.c_str());
    std::snprintf(m.thermo_date, sizeof(m.thermo_date), "%s", j.thermofoil_ready_date.c_str());
    m.quote_price = static_cast<float>(j.quote_price);
    m.paintable_mdf = j.paintable_mdf;
    m.color_verified = j.color_verified;
    m.piece_drafts.clear();
    for (const auto& p : j.pieces) {
        JobPieceDraft d;
        d.id = p.id;
        d.width = static_cast<float>(p.width);
        d.height = static_cast<float>(p.height);
        d.quantity = static_cast<int>(p.quantity);
        d.completed_qty = static_cast<int>(p.completed_qty);
        std::snprintf(d.color, sizeof(d.color), "%s", p.color.c_str());
        d.part_type_idx = p.is_hamper ? 2 : (p.is_drawer ? 1 : 0);
        d.is_slab = p.is_slab;
        d.wood_grain = p.wood_grain;
        d.vertical_grain = p.vertical_grain;
        m.piece_drafts.push_back(d);
    }
    if (m.piece_drafts.empty()) m.piece_drafts.push_back(JobPieceDraft{});
}

inline void render_job_and_inv_modals(ThermoStore& st, const std::string& db_path, ModalEditorState& m, std::string& status_msg) {
    ImGuiID job_popup_id = ImGui::GetID("JobEditorModal");
    if (m.open_job_modal) {
        ImGui::OpenPopup(job_popup_id);
        m.open_job_modal = false;
    }

    ImGui::SetNextWindowSize(ImVec2(860, 560), ImGuiCond_Appearing);
    if (ImGui::BeginPopupModal("JobEditorModal", nullptr, ImGuiWindowFlags_NoSavedSettings)) {
        ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), m.editing_job_id == 0 ? "CREATE NEW JOB" : "EDIT JOB & PIECES");
        ImGui::Separator();

        ImGui::SetNextItemWidth(220); ImGui::InputText("Job Name", m.job_name, sizeof(m.job_name));
        ImGui::SameLine();
        ImGui::SetNextItemWidth(140); ImGui::InputText("Job #", m.job_number, sizeof(m.job_number));
        ImGui::SameLine();
        ImGui::SetNextItemWidth(120); ImGui::InputFloat("Quote ($)", &m.quote_price, 10.0f, 100.0f, "%.2f");

        ImGui::SetNextItemWidth(150); ImGui::InputText("Install Date", m.install_date, sizeof(m.install_date));
        ImGui::SameLine();
        ImGui::SetNextItemWidth(150); ImGui::InputText("Thermo Ready", m.thermo_date, sizeof(m.thermo_date));
        ImGui::SameLine();
        ImGui::Checkbox("Paintable MDF", &m.paintable_mdf);
        ImGui::SameLine();
        ImGui::Checkbox("Color Verified", &m.color_verified);

        ImGui::Spacing();
        if (ImGui::Button("+ Add Piece Row")) m.piece_drafts.push_back(JobPieceDraft{});

        ImGui::BeginChild("PieceRowsScroll", ImVec2(0, -45), true);
        const char* types[] = {"Door", "Drawer", "Hamper"};
        for (size_t i = 0; i < m.piece_drafts.size(); ++i) {
            auto& d = m.piece_drafts[i];
            ImGui::PushID(static_cast<int>(i));
            ImGui::SetNextItemWidth(68); ImGui::InputFloat("W", &d.width, 0, 0, "%.3f");
            ImGui::SameLine();
            ImGui::SetNextItemWidth(68); ImGui::InputFloat("H", &d.height, 0, 0, "%.3f");
            ImGui::SameLine();
            ImGui::SetNextItemWidth(55); ImGui::InputInt("Qty", &d.quantity, 0);
            ImGui::SameLine();
            ImGui::SetNextItemWidth(120); ImGui::InputText("##col", d.color, sizeof(d.color));
            ImGui::SameLine();
            ImGui::SetNextItemWidth(85); ImGui::Combo("##type", &d.part_type_idx, types, 3);
            ImGui::SameLine();
            ImGui::Checkbox("Slab", &d.is_slab);
            ImGui::SameLine();
            ImGui::Checkbox("Grain", &d.wood_grain);
            if (d.wood_grain) {
                ImGui::SameLine();
                ImGui::Checkbox("V-Grain", &d.vertical_grain);
            }
            ImGui::SameLine();
            if (ImGui::SmallButton("X") && m.piece_drafts.size() > 1) {
                m.piece_drafts.erase(m.piece_drafts.begin() + i);
                ImGui::PopID();
                break;
            }
            ImGui::PopID();
        }
        ImGui::EndChild();
                if (ImGui::Button("Save Job", ImVec2(140, 30))) {
            std::time_t now = std::time(nullptr);
            char today[16];
            std::strftime(today, sizeof(today), "%Y-%m-%d", std::localtime(&now));

            JobRecord* target = nullptr;
            if (m.editing_job_id > 0) {
                auto it = std::find_if(st.jobs.begin(), st.jobs.end(), [&](const JobRecord& j) { return j.id == m.editing_job_id; });
                if (it != st.jobs.end()) target = &(*it);
            }
            if (!target) {
                st.jobs.push_back(JobRecord{});
                target = &st.jobs.back();
                target->id = st.next_id++;
                target->creation_date = today;
                target->status = "active";
            }

            target->job_name = m.job_name;
            target->job_number = m.job_number;
            target->installation_date = m.install_date;
            target->thermofoil_ready_date = m.thermo_date;
            target->quote_price = m.quote_price;
            target->paintable_mdf = m.paintable_mdf;
            target->color_verified = m.color_verified;
            target->pieces.clear();

            for (const auto& d : m.piece_drafts) {
                if (d.width <= 0.0f || d.height <= 0.0f) continue;
                PieceRecord p;
                p.id = d.id > 0 ? d.id : st.next_id++;
                p.width = d.width;
                p.height = d.height;
                p.quantity = std::max(1, d.quantity);
                p.completed_qty = std::min(p.quantity, static_cast<int64_t>(d.completed_qty));
                p.color = m.paintable_mdf ? "Paintable MDF" : d.color;
                p.part_type = types[d.part_type_idx];
                p.is_drawer = (d.part_type_idx == 1);
                p.is_hamper = (d.part_type_idx == 2);
                p.is_slab = !p.is_drawer && d.is_slab;
                p.wood_grain = d.wood_grain;
                p.vertical_grain = d.wood_grain && d.vertical_grain;
                p.lock_grain = d.wood_grain;
                target->pieces.push_back(std::move(p));
            }

            save_store_db(db_path, st);
            status_msg = "Saved job #" + target->job_number;
            ImGui::CloseCurrentPopup();
        }
        ImGui::SameLine();
        if (ImGui::Button("Cancel", ImVec2(110, 30))) ImGui::CloseCurrentPopup();
        ImGui::EndPopup();
    }

    ImGuiID inv_popup_id = ImGui::GetID("AddInvModal");
    if (m.open_inv_modal) {
        ImGui::OpenPopup(inv_popup_id);
        m.open_inv_modal = false;
    }

    ImGui::SetNextWindowSize(ImVec2(460, 0), ImGuiCond_Appearing);
    if (ImGui::BeginPopupModal("AddInvModal", nullptr, ImGuiWindowFlags_NoSavedSettings)) {
        ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "ADD INVENTORY ITEM");
        ImGui::Separator();

        ImGui::InputText("Item Name", m.inv_name, sizeof(m.inv_name));
        ImGui::InputText("Category", m.inv_cat, sizeof(m.inv_cat));
        ImGui::InputFloat("Initial Quantity", &m.inv_qty, 1.0f, 5.0f, "%.2f");
        ImGui::InputText("Unit (rolls, sheets, pcs)", m.inv_unit, sizeof(m.inv_unit));
        ImGui::InputFloat("Low Stock Alert Threshold", &m.inv_min, 1.0f, 5.0f, "%.2f");
        ImGui::InputFloat("Unit Cost ($)", &m.inv_cost, 1.0f, 10.0f, "%.2f");
        ImGui::InputText("Notes", m.inv_notes, sizeof(m.inv_notes));

        ImGui::Spacing();
        if (ImGui::Button("Add Item", ImVec2(130, 28)) && std::strlen(m.inv_name) > 0) {
            std::time_t now = std::time(nullptr);
            char today[32];
            std::strftime(today, sizeof(today), "%Y-%m-%d %H:%M", std::localtime(&now));
            st.inventory.push_back({
                st.next_id++, m.inv_name, m.inv_cat, m.inv_qty, m.inv_qty,
                m.inv_unit, m.inv_min, m.inv_cost, m.inv_notes, today
            });
            save_store_db(db_path, st);
            status_msg = std::string("Added inventory item: ") + m.inv_name;
            ImGui::CloseCurrentPopup();
        }
        ImGui::SameLine();
        if (ImGui::Button("Cancel", ImVec2(100, 28))) ImGui::CloseCurrentPopup();
        ImGui::EndPopup();
    }
}

} 
