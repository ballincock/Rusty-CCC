#pragma once
#include "calc.hpp"
#include <chrono>
#include <nlohmann/json.hpp>
#include <sqlite3.h>
#include <string>
#include <vector>

namespace thermo {

using json = nlohmann::json;

struct PieceRecord {
    int64_t id = 0;
    double width = 0.0;
    double height = 0.0;
    int64_t quantity = 1;
    int64_t completed_qty = 0;
    std::string color = "White";
    std::string part_type = "Door";
    bool wood_grain = false;
    bool vertical_grain = false;
    bool is_drawer = false;
    bool is_slab = false;
    bool is_hamper = false;
    std::string handle_position = "None";
    bool lock_grain = false;
};

struct NoteRecord {
    int64_t id = 0;
    std::string note_text;
    std::string created_at;
    std::string author;
};

struct JobRecord {
    int64_t id = 0;
    std::string job_name;
    std::string job_number;
    std::string creation_date;
    std::string installation_date;
    std::string thermofoil_ready_date;
    bool paintable_mdf = false;
    bool color_verified = false;
    double quote_price = 0.0;
    std::string status = "active";
    std::vector<PieceRecord> pieces;
    std::vector<NoteRecord> notes;

    bool is_open() const { return status == "active" || status == "rework_required"; }
};

struct InventoryItem {
    int64_t id = 0;
    std::string name;
    std::string category;
    double quantity = 0.0;
    double initial_quantity = 0.0;
    std::string unit;
    double min_threshold = 0.0;
    double unit_cost = 0.0;
    std::string notes;
    std::string updated_at;
};

struct ChatMessage {
    int64_t id = 0;
    std::string username;
    std::string recipient = "ALL";
    std::string message;
    std::string created_at;
    std::vector<std::string> seen_by;
};

struct RunLogEntry {
    int64_t id = 0;
    int64_t job_id = 0;
    std::string job_number;
    std::string color;
    int64_t pieces_count = 0;
    double sq_ft = 0.0;
    int64_t tables_count = 0;
    uint64_t timestamp_ms = 0;
    std::string operator_name;
    double material_cost = 0.0;
};

struct IncidentLogEntry {
    int64_t id = 0;
    int64_t job_id = 0;
    std::string job_number;
    std::string job_name;
    std::string kind = "go_back";
    std::string reason;
    bool ccc_fault = false;
    std::string created_at;
    uint64_t timestamp_ms = 0;
    std::string reported_by;
};

struct ThermoStore {
    int64_t next_id = 1;
    std::vector<JobRecord> jobs;
    std::vector<InventoryItem> inventory;
    std::vector<ChatMessage> chat;
    std::string live_table_json = R"({"tables":[],"lockedColor":null})";
    std::vector<RunLogEntry> run_logs;
    std::vector<IncidentLogEntry> incidents;
    json raw_snapshot = json::object();
};

inline void parse_store(const std::string& raw, ThermoStore& st) {
    auto j = json::parse(raw, nullptr, false);
    if (j.is_discarded() || !j.is_object()) return;
    st.raw_snapshot = j;
    st.next_id = j.value("next_id", int64_t{1});
    st.live_table_json = j.value("live_table_json", std::string(R"({"tables":[],"lockedColor":null})"));

    st.jobs.clear();
    if (j.contains("jobs") && j["jobs"].is_array()) {
        for (const auto& jb : j["jobs"]) {
            JobRecord r;
            r.id = jb.value("id", int64_t{0});
            r.job_name = jb.value("job_name", "");
            r.job_number = jb.value("job_number", "");
            r.creation_date = jb.value("creation_date", "");
            r.installation_date = jb.value("installation_date", "");
            r.thermofoil_ready_date = jb.value("thermofoil_ready_date", "");
            r.paintable_mdf = jb.value("paintable_mdf", false);
            r.color_verified = jb.value("color_verified", false);
            r.quote_price = jb.value("quote_price", 0.0);
            r.status = jb.value("status", "active");
            if (jb.contains("pieces") && jb["pieces"].is_array()) {
                for (const auto& pc : jb["pieces"]) {
                    PieceRecord p;
                    p.id = pc.value("id", int64_t{0});
                    p.width = pc.value("width", 0.0);
                    p.height = pc.value("height", 0.0);
                    p.quantity = pc.value("quantity", int64_t{1});
                    p.completed_qty = pc.value("completed_qty", int64_t{0});
                    p.color = pc.value("color", "White");
                    p.part_type = pc.value("part_type", "Door");
                    p.wood_grain = pc.value("wood_grain", false);
                    p.vertical_grain = pc.value("vertical_grain", false);
                    p.is_drawer = pc.value("is_drawer", false);
                    p.is_slab = pc.value("is_slab", false);
                    p.is_hamper = pc.value("is_hamper", false);
                    p.handle_position = pc.value("handle_position", "None");
                    p.lock_grain = pc.value("lock_grain", false);
                    r.pieces.push_back(std::move(p));
                }
            }
            if (jb.contains("notes") && jb["notes"].is_array()) {
                for (const auto& nt : jb["notes"]) {
                    r.notes.push_back({nt.value("id", int64_t{0}), nt.value("note_text", ""), nt.value("created_at", ""), nt.value("author", "")});
                }
            }
            st.jobs.push_back(std::move(r));
        }
    }

    st.inventory.clear();
    if (j.contains("inventory") && j["inventory"].is_array()) {
        for (const auto& iv : j["inventory"]) {
            st.inventory.push_back({
                iv.value("id", int64_t{0}), iv.value("name", ""), iv.value("category", ""),
                iv.value("quantity", 0.0), iv.value("initial_quantity", 0.0), iv.value("unit", ""),
                iv.value("min_threshold", 0.0), iv.value("unit_cost", 0.0),
                iv.value("notes", ""), iv.value("updated_at", "")
            });
        }
    }

    st.chat.clear();
    if (j.contains("chat") && j["chat"].is_array()) {
        for (const auto& cm : j["chat"]) {
            ChatMessage m{cm.value("id", int64_t{0}), cm.value("username", ""), cm.value("recipient", "ALL"), cm.value("message", ""), cm.value("created_at", ""), {}};
            if (cm.contains("seen_by") && cm["seen_by"].is_array()) {
                for (const auto& s : cm["seen_by"]) m.seen_by.push_back(s.get<std::string>());
            }
            st.chat.push_back(std::move(m));
        }
    }

    st.run_logs.clear();
    if (j.contains("run_logs") && j["run_logs"].is_array()) {
        for (const auto& rl : j["run_logs"]) {
            st.run_logs.push_back({
                rl.value("id", int64_t{0}), rl.value("job_id", int64_t{0}), rl.value("job_number", ""),
                rl.value("color", ""), rl.value("pieces_count", int64_t{0}), rl.value("sq_ft", 0.0),
                rl.value("tables_count", int64_t{0}), rl.value("timestamp_ms", uint64_t{0}),
                rl.value("operator", ""), rl.value("material_cost", 0.0)
            });
        }
    }

    st.incidents.clear();
    if (j.contains("incidents") && j["incidents"].is_array()) {
        for (const auto& ic : j["incidents"]) {
            st.incidents.push_back({
                ic.value("id", int64_t{0}), ic.value("job_id", int64_t{0}), ic.value("job_number", ""),
                ic.value("job_name", ""), ic.value("kind", "go_back"), ic.value("reason", ""),
                ic.value("ccc_fault", false), ic.value("created_at", ""),
                ic.value("timestamp_ms", uint64_t{0}), ic.value("reported_by", "")
            });
        }
    }
}
inline bool load_store_db(const std::string& db_path, ThermoStore& st) {
    sqlite3* db = nullptr;
    if (sqlite3_open(db_path.c_str(), &db) != SQLITE_OK) {
        if (db) sqlite3_close(db);
        return false;
    }
    sqlite3_exec(db, "PRAGMA journal_mode = WAL;", nullptr, nullptr, nullptr);
    sqlite3_stmt* stmt = nullptr;
    const char* sql = "SELECT payload_json FROM store_snapshot WHERE id = 1;";
    bool ok = false;
    if (sqlite3_prepare_v2(db, sql, -1, &stmt, nullptr) == SQLITE_OK) {
        if (sqlite3_step(stmt) == SQLITE_ROW) {
            const unsigned char* txt = sqlite3_column_text(stmt, 0);
            if (txt) {
                parse_store(reinterpret_cast<const char*>(txt), st);
                ok = true;
            }
        }
        sqlite3_finalize(stmt);
    }
    sqlite3_close(db);
    return ok;
}

inline bool save_store_db(const std::string& db_path, ThermoStore& st) {
    json j = st.raw_snapshot.is_object() ? st.raw_snapshot : json::object();
    j["next_id"] = st.next_id;
    j["live_table_json"] = st.live_table_json;

    json j_jobs = json::array();
    for (const auto& jb : st.jobs) {
        json j_pcs = json::array();
        for (const auto& p : jb.pieces) {
            j_pcs.push_back({
                {"id", p.id}, {"width", p.width}, {"height", p.height},
                {"quantity", p.quantity}, {"completed_qty", p.completed_qty},
                {"color", p.color}, {"part_type", p.part_type},
                {"wood_grain", p.wood_grain}, {"vertical_grain", p.vertical_grain},
                {"is_drawer", p.is_drawer}, {"is_slab", p.is_slab}, {"is_hamper", p.is_hamper},
                {"handle_position", p.handle_position}, {"lock_grain", p.lock_grain}
            });
        }
        json j_notes = json::array();
        for (const auto& n : jb.notes) {
            j_notes.push_back({{"id", n.id}, {"note_text", n.note_text}, {"created_at", n.created_at}, {"author", n.author}});
        }
        j_jobs.push_back({
            {"id", jb.id}, {"job_name", jb.job_name}, {"job_number", jb.job_number},
            {"creation_date", jb.creation_date}, {"installation_date", jb.installation_date},
            {"thermofoil_ready_date", jb.thermofoil_ready_date}, {"paintable_mdf", jb.paintable_mdf},
            {"color_verified", jb.color_verified}, {"quote_price", jb.quote_price},
            {"status", jb.status}, {"pieces", j_pcs}, {"notes", j_notes}
        });
    }
    j["jobs"] = j_jobs;

    json j_inv = json::array();
    for (const auto& iv : st.inventory) {
        j_inv.push_back({
            {"id", iv.id}, {"name", iv.name}, {"category", iv.category},
            {"quantity", iv.quantity}, {"initial_quantity", iv.initial_quantity},
            {"unit", iv.unit}, {"min_threshold", iv.min_threshold},
            {"unit_cost", iv.unit_cost}, {"notes", iv.notes}, {"updated_at", iv.updated_at}
        });
    }
    j["inventory"] = j_inv;

    json j_chat = json::array();
    for (const auto& cm : st.chat) {
        j_chat.push_back({
            {"id", cm.id}, {"username", cm.username}, {"recipient", cm.recipient},
            {"message", cm.message}, {"created_at", cm.created_at}, {"seen_by", cm.seen_by}
        });
    }
    j["chat"] = j_chat;

    json j_logs = json::array();
    for (const auto& rl : st.run_logs) {
        j_logs.push_back({
            {"id", rl.id}, {"job_id", rl.job_id}, {"job_number", rl.job_number},
            {"color", rl.color}, {"pieces_count", rl.pieces_count}, {"sq_ft", rl.sq_ft},
            {"tables_count", rl.tables_count}, {"timestamp_ms", rl.timestamp_ms},
            {"operator", rl.operator_name}, {"material_cost", rl.material_cost}
        });
    }
    j["run_logs"] = j_logs;

    st.raw_snapshot = j;
    std::string serialized = j.dump();

    sqlite3* db = nullptr;
    if (sqlite3_open(db_path.c_str(), &db) != SQLITE_OK) {
        if (db) sqlite3_close(db);
        return false;
    }
    sqlite3_exec(db, "PRAGMA journal_mode = WAL; CREATE TABLE IF NOT EXISTS store_snapshot (id INTEGER PRIMARY KEY CHECK (id = 1), payload_json TEXT NOT NULL, updated_at_ms INTEGER NOT NULL);", nullptr, nullptr, nullptr);

    auto now_ms = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch()).count();

    sqlite3_stmt* stmt = nullptr;
    const char* sql = "INSERT INTO store_snapshot (id, payload_json, updated_at_ms) VALUES (1, ?1, ?2) "
                      "ON CONFLICT(id) DO UPDATE SET payload_json = excluded.payload_json, updated_at_ms = excluded.updated_at_ms;";
    bool ok = false;
    if (sqlite3_prepare_v2(db, sql, -1, &stmt, nullptr) == SQLITE_OK) {
        sqlite3_bind_text(stmt, 1, serialized.c_str(), -1, SQLITE_TRANSIENT);
        sqlite3_bind_int64(stmt, 2, now_ms);
        ok = (sqlite3_step(stmt) == SQLITE_DONE);
        sqlite3_finalize(stmt);
    }
    sqlite3_close(db);
    return ok;
}

inline std::string run_table_and_persist(
    const std::string& db_path,
    ThermoStore& st,
    const NestedBed& bed,
    const std::string& actor
) {
    if (bed.placed.empty()) return "Table is empty.";

    std::time_t now_t = std::time(nullptr);
    char today[16];
    std::strftime(today, sizeof(today), "%Y-%m-%d", std::localtime(&now_t));
    uint64_t now_ms = static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch()).count());

    std::map<int64_t, std::map<int64_t, int64_t>> runs_by_job;
    for (const auto& p : bed.placed) {
        runs_by_job[p.job_id][p.piece_id] += 1;
    }

    std::map<std::string, double> color_sqft;
    std::vector<RunLogEntry> new_logs;
    int64_t total_pcs_done = 0;

    for (auto& [jid, piece_map] : runs_by_job) {
        auto jit = std::find_if(st.jobs.begin(), st.jobs.end(), [&](const JobRecord& j) { return j.id == jid; });
        if (jit == st.jobs.end()) continue;

        for (auto& pc : jit->pieces) {
            auto pit = piece_map.find#pragma once
#include "calc.hpp"
#include <chrono>
#include <nlohmann/json.hpp>
#include <sqlite3.h>
#include <string>
#include <vector>

namespace thermo {

using json = nlohmann::json;

struct PieceRecord {
    int64_t id = 0;
    double width = 0.0;
    double height = 0.0;
    int64_t quantity = 1;
    int64_t completed_qty = 0;
    std::string color = "White";
    std::string part_type = "Door";
    bool wood_grain = false;
    bool vertical_grain = false;
    bool is_drawer = false;
    bool is_slab = false;
    bool is_hamper = false;
    std::string handle_position = "None";
    bool lock_grain = false;
};

struct NoteRecord {
    int64_t id = 0;
    std::string note_text;
    std::string created_at;
    std::string author;
};

struct JobRecord {
    int64_t id = 0;
    std::string job_name;
    std::string job_number;
    std::string creation_date;
    std::string installation_date;
    std::string thermofoil_ready_date;
    bool paintable_mdf = false;
    bool color_verified = false;
    double quote_price = 0.0;
    std::string status = "active";
    std::vector<PieceRecord> pieces;
    std::vector<NoteRecord> notes;

    bool is_open() const { return status == "active" || status == "rework_required"; }
};

struct InventoryItem {
    int64_t id = 0;
    std::string name;
    std::string category;
    double quantity = 0.0;
    double initial_quantity = 0.0;
    std::string unit;
    double min_threshold = 0.0;
    double unit_cost = 0.0;
    std::string notes;
    std::string updated_at;
};

struct ChatMessage {
    int64_t id = 0;
    std::string username;
    std::string recipient = "ALL";
    std::string message;
    std::string created_at;
    std::vector<std::string> seen_by;
};

struct RunLogEntry {
    int64_t id = 0;
    int64_t job_id = 0;
    std::string job_number;
    std::string color;
    int64_t pieces_count = 0;
    double sq_ft = 0.0;
    int64_t tables_count = 0;
    uint64_t timestamp_ms = 0;
    std::string operator_name;
    double material_cost = 0.0;
};

struct IncidentLogEntry {
    int64_t id = 0;
    int64_t job_id = 0;
    std::string job_number;
    std::string job_name;
    std::string kind = "go_back";
    std::string reason;
    bool ccc_fault = false;
    std::string created_at;
    uint64_t timestamp_ms = 0;
    std::string reported_by;
};

struct ThermoStore {
    int64_t next_id = 1;
    std::vector<JobRecord> jobs;
    std::vector<InventoryItem> inventory;
    std::vector<ChatMessage> chat;
    std::string live_table_json = R"({"tables":[],"lockedColor":null})";
    std::vector<RunLogEntry> run_logs;
    std::vector<IncidentLogEntry> incidents;
    json raw_snapshot = json::object();
};

inline void parse_store(const std::string& raw, ThermoStore& st) {
    auto j = json::parse(raw, nullptr, false);
    if (j.is_discarded() || !j.is_object()) return;
    st.raw_snapshot = j;
    st.next_id = j.value("next_id", int64_t{1});
    st.live_table_json = j.value("live_table_json", std::string(R"({"tables":[],"lockedColor":null})"));

    st.jobs.clear();
    if (j.contains("jobs") && j["jobs"].is_array()) {
        for (const auto& jb : j["jobs"]) {
            JobRecord r;
            r.id = jb.value("id", int64_t{0});
            r.job_name = jb.value("job_name", "");
            r.job_number = jb.value("job_number", "");
            r.creation_date = jb.value("creation_date", "");
            r.installation_date = jb.value("installation_date", "");
            r.thermofoil_ready_date = jb.value("thermofoil_ready_date", "");
            r.paintable_mdf = jb.value("paintable_mdf", false);
            r.color_verified = jb.value("color_verified", false);
            r.quote_price = jb.value("quote_price", 0.0);
            r.status = jb.value("status", "active");
            if (jb.contains("pieces") && jb["pieces"].is_array()) {
                for (const auto& pc : jb["pieces"]) {
                    PieceRecord p;
                    p.id = pc.value("id", int64_t{0});
                    p.width = pc.value("width", 0.0);
                    p.height = pc.value("height", 0.0);
                    p.quantity = pc.value("quantity", int64_t{1});
                    p.completed_qty = pc.value("completed_qty", int64_t{0});
                    p.color = pc.value("color", "White");
                    p.part_type = pc.value("part_type", "Door");
                    p.wood_grain = pc.value("wood_grain", false);
                    p.vertical_grain = pc.value("vertical_grain", false);
                    p.is_drawer = pc.value("is_drawer", false);
                    p.is_slab = pc.value("is_slab", false);
                    p.is_hamper = pc.value("is_hamper", false);
                    p.handle_position = pc.value("handle_position", "None");
                    p.lock_grain = pc.value("lock_grain", false);
                    r.pieces.push_back(std::move(p));
                }
            }
            if (jb.contains("notes") && jb["notes"].is_array()) {
                for (const auto& nt : jb["notes"]) {
                    r.notes.push_back({nt.value("id", int64_t{0}), nt.value("note_text", ""), nt.value("created_at", ""), nt.value("author", "")});
                }
            }
            st.jobs.push_back(std::move(r));
        }
    }

    st.inventory.clear();
    if (j.contains("inventory") && j["inventory"].is_array()) {
        for (const auto& iv : j["inventory"]) {
            st.inventory.push_back({
                iv.value("id", int64_t{0}), iv.value("name", ""), iv.value("category", ""),
                iv.value("quantity", 0.0), iv.value("initial_quantity", 0.0), iv.value("unit", ""),
                iv.value("min_threshold", 0.0), iv.value("unit_cost", 0.0),
                iv.value("notes", ""), iv.value("updated_at", "")
            });
        }
    }

    st.chat.clear();
    if (j.contains("chat") && j["chat"].is_array()) {
        for (const auto& cm : j["chat"]) {
            ChatMessage m{cm.value("id", int64_t{0}), cm.value("username", ""), cm.value("recipient", "ALL"), cm.value("message", ""), cm.value("created_at", ""), {}};
            if (cm.contains("seen_by") && cm["seen_by"].is_array()) {
                for (const auto& s : cm["seen_by"]) m.seen_by.push_back(s.get<std::string>());
            }
            st.chat.push_back(std::move(m));
        }
    }

    st.run_logs.clear();
    if (j.contains("run_logs") && j["run_logs"].is_array()) {
        for (const auto& rl : j["run_logs"]) {
            st.run_logs.push_back({
                rl.value("id", int64_t{0}), rl.value("job_id", int64_t{0}), rl.value("job_number", ""),
                rl.value("color", ""), rl.value("pieces_count", int64_t{0}), rl.value("sq_ft", 0.0),
                rl.value("tables_count", int64_t{0}), rl.value("timestamp_ms", uint64_t{0}),
                rl.value("operator", ""), rl.value("material_cost", 0.0)
            });
        }
    }

    st.incidents.clear();
    if (j.contains("incidents") && j["incidents"].is_array()) {
        for (const auto& ic : j["incidents"]) {
            st.incidents.push_back({
                ic.value("id", int64_t{0}), ic.value("job_id", int64_t{0}), ic.value("job_number", ""),
                ic.value("job_name", ""), ic.value("kind", "go_back"), ic.value("reason", ""),
                ic.value("ccc_fault", false), ic.value("created_at", ""),
                ic.value("timestamp_ms", uint64_t{0}), ic.value("reported_by", "")
            });
        }
    }
}
inline bool load_store_db(const std::string& db_path, ThermoStore& st) {
    sqlite3* db = nullptr;
    if (sqlite3_open(db_path.c_str(), &db) != SQLITE_OK) {
        if (db) sqlite3_close(db);
        return false;
    }
    sqlite3_exec(db, "PRAGMA journal_mode = WAL;", nullptr, nullptr, nullptr);
    sqlite3_stmt* stmt = nullptr;
    const char* sql = "SELECT payload_json FROM store_snapshot WHERE id = 1;";
    bool ok = false;
    if (sqlite3_prepare_v2(db, sql, -1, &stmt, nullptr) == SQLITE_OK) {
        if (sqlite3_step(stmt) == SQLITE_ROW) {
            const unsigned char* txt = sqlite3_column_text(stmt, 0);
            if (txt) {
                parse_store(reinterpret_cast<const char*>(txt), st);
                ok = true;
            }
        }
        sqlite3_finalize(stmt);
    }
    sqlite3_close(db);
    return ok;
}

inline bool save_store_db(const std::string& db_path, ThermoStore& st) {
    json j = st.raw_snapshot.is_object() ? st.raw_snapshot : json::object();
    j["next_id"] = st.next_id;
    j["live_table_json"] = st.live_table_json;

    json j_jobs = json::array();
    for (const auto& jb : st.jobs) {
        json j_pcs = json::array();
        for (const auto& p : jb.pieces) {
            j_pcs.push_back({
                {"id", p.id}, {"width", p.width}, {"height", p.height},
                {"quantity", p.quantity}, {"completed_qty", p.completed_qty},
                {"color", p.color}, {"part_type", p.part_type},
                {"wood_grain", p.wood_grain}, {"vertical_grain", p.vertical_grain},
                {"is_drawer", p.is_drawer}, {"is_slab", p.is_slab}, {"is_hamper", p.is_hamper},
                {"handle_position", p.handle_position}, {"lock_grain", p.lock_grain}
            });
        }
        json j_notes = json::array();
        for (const auto& n : jb.notes) {
            j_notes.push_back({{"id", n.id}, {"note_text", n.note_text}, {"created_at", n.created_at}, {"author", n.author}});
        }
        j_jobs.push_back({
            {"id", jb.id}, {"job_name", jb.job_name}, {"job_number", jb.job_number},
            {"creation_date", jb.creation_date}, {"installation_date", jb.installation_date},
            {"thermofoil_ready_date", jb.thermofoil_ready_date}, {"paintable_mdf", jb.paintable_mdf},
            {"color_verified", jb.color_verified}, {"quote_price", jb.quote_price},
            {"status", jb.status}, {"pieces", j_pcs}, {"notes", j_notes}
        });
    }
    j["jobs"] = j_jobs;

    json j_inv = json::array();
    for (const auto& iv : st.inventory) {
        j_inv.push_back({
            {"id", iv.id}, {"name", iv.name}, {"category", iv.category},
            {"quantity", iv.quantity}, {"initial_quantity", iv.initial_quantity},
            {"unit", iv.unit}, {"min_threshold", iv.min_threshold},
            {"unit_cost", iv.unit_cost}, {"notes", iv.notes}, {"updated_at", iv.updated_at}
        });
    }
    j["inventory"] = j_inv;

    json j_chat = json::array();
    for (const auto& cm : st.chat) {
        j_chat.push_back({
            {"id", cm.id}, {"username", cm.username}, {"recipient", cm.recipient},
            {"message", cm.message}, {"created_at", cm.created_at}, {"seen_by", cm.seen_by}
        });
    }
    j["chat"] = j_chat;

    json j_logs = json::array();
    for (const auto& rl : st.run_logs) {
        j_logs.push_back({
            {"id", rl.id}, {"job_id", rl.job_id}, {"job_number", rl.job_number},
            {"color", rl.color}, {"pieces_count", rl.pieces_count}, {"sq_ft", rl.sq_ft},
            {"tables_count", rl.tables_count}, {"timestamp_ms", rl.timestamp_ms},
            {"operator", rl.operator_name}, {"material_cost", rl.material_cost}
        });
    }
    j["run_logs"] = j_logs;

    st.raw_snapshot = j;
    std::string serialized = j.dump();

    sqlite3* db = nullptr;
    if (sqlite3_open(db_path.c_str(), &db) != SQLITE_OK) {
        if (db) sqlite3_close(db);
        return false;
    }
    sqlite3_exec(db, "PRAGMA journal_mode = WAL; CREATE TABLE IF NOT EXISTS store_snapshot (id INTEGER PRIMARY KEY CHECK (id = 1), payload_json TEXT NOT NULL, updated_at_ms INTEGER NOT NULL);", nullptr, nullptr, nullptr);

    auto now_ms = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch()).count();

    sqlite3_stmt* stmt = nullptr;
    const char* sql = "INSERT INTO store_snapshot (id, payload_json, updated_at_ms) VALUES (1, ?1, ?2) "
                      "ON CONFLICT(id) DO UPDATE SET payload_json = excluded.payload_json, updated_at_ms = excluded.updated_at_ms;";
    bool ok = false;
    if (sqlite3_prepare_v2(db, sql, -1, &stmt, nullptr) == SQLITE_OK) {
        sqlite3_bind_text(stmt, 1, serialized.c_str(), -1, SQLITE_TRANSIENT);
        sqlite3_bind_int64(stmt, 2, now_ms);
        ok = (sqlite3_step(stmt) == SQLITE_DONE);
        sqlite3_finalize(stmt);
    }
    sqlite3_close(db);
    return ok;
}

inline std::string run_table_and_persist(
    const std::string& db_path,
    ThermoStore& st,
    const NestedBed& bed,
    const std::string& actor
) {
    if (bed.placed.empty()) return "Table is empty.";

    std::time_t now_t = std::time(nullptr);
    char today[16];
    std::strftime(today, sizeof(today), "%Y-%m-%d", std::localtime(&now_t));
    uint64_t now_ms = static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch()).count());

    std::map<int64_t, std::map<int64_t, int64_t>> runs_by_job;
    for (const auto& p : bed.placed) {
        runs_by_job[p.job_id][p.piece_id] += 1;
    }

    std::map<std::string, double> color_sqft;
    std::vector<RunLogEntry> new_logs;
    int64_t total_pcs_done = 0;

    for (auto& [jid, piece_map] : runs_by_job) {
        auto jit = std::find_if(st.jobs.begin(), st.jobs.end(), [&](const JobRecord& j) { return j.id == jid; });
        if (jit == st.jobs.end()) continue;

        for (auto& pc : jit->pieces) {
            auto pit = piece_map.find(pc.id);
            if (pit == piece_map.end()) continue;
            int64_t add = std::max<int64_t>(0, std::min<int64_t>(pit->second, pc.quantity - pc.completed_qty));
            if (add > 0) {
                pc.completed_qty += add;
                total_pcs_done += add;
                double sqft = ((pc.width * pc.height) / 144.0) * static_cast<double>(add);
                color_sqft[pc.color] += sqft;
                new_logs.push_back({
                    st.next_id++, jid, jit->job_number, pc.color, add, sqft, 0, now_ms, actor, 0.0
                });
            }
        }
    }

    double total_sqft = 0.0;
    for (const auto& [col, sf] : color_sqft) total_sqft += sf;
    double mdf_used = std::round((total_sqft / 32.0) * 100.0) / 100.0;
    double foil_yds = 3.0; 
    double total_cost = 0.0;

    if (mdf_used > 0.0) {
        for (auto& iv : st.inventory) {
            std::string cat = iv.category;
            std::transform(cat.begin(), cat.end(), cat.begin(), ::tolower);
            if (cat == "mdf sheets" && iv.quantity > 0.0) {
                if (iv.initial_quantity <= 0.0) iv.initial_quantity = iv.quantity;
                total_cost += mdf_used * std::max(0.0, iv.unit_cost);
                iv.quantity = std::round(std::max(0.0, iv.quantity - mdf_used) * 100.0) / 100.0;
                iv.updated_at = today;
                break;
            }
        }
    }

    if (total_sqft > 0.0) {
        for (const auto& [col, sf] : color_sqft) {
            double yds_for_col = foil_yds * (sf / total_sqft);
            std::string col_low = col;
            std::transform(col_low.begin(), col_low.end(), col_low.begin(), ::tolower);
            for (auto& iv : st.inventory) {
                std::string cat = iv.category;
                std::string nm = iv.name;
                std::transform(cat.begin(), cat.end(), cat.begin(), ::tolower);
                std::transform(nm.begin(), nm.end(), nm.begin(), ::tolower);
                if (cat == "thermofoil rolls" && !col_low.empty() && (nm == col_low || nm.find(col_low) != std::string::npos)) {
                    if (iv.initial_quantity <= 0.0) iv.initial_quantity = iv.quantity;
                    std::string u = iv.unit;
                    std::transform(u.begin(), u.end(), u.begin(), ::tolower);
                    bool is_yds = (u.find("yd") != std::string::npos || u.find("yard") != std::string::npos);
                    double deduct = is_yds ? yds_for_col : (yds_for_col / 100.0);
                    total_cost += deduct * std::max(0.0, iv.unit_cost);
                    iv.quantity = std::round(std::max(0.0, iv.quantity - deduct) * 100.0) / 100.0;
                    iv.updated_at = today;
                    break;
                }
            }
        }
    }

    total_cost = std::round(total_cost * 100.0) / 100.0;
    if (!new_logs.empty()) {
        new_logs[0].tables_count = 1;
        new_logs[0].material_cost = total_cost;
    }
    for (auto& lg : new_logs) st.run_logs.push_back(std::move(lg));

    save_store_db(db_path, st);

    char msg[160];
    std::snprintf(msg, sizeof(msg), "Table #%d ran! %lld pcs done • MDF: %.2f sheets • Foil: %.1f yds • Cost: $%.2f",
                  bed.num, (long long)total_pcs_done, mdf_used, foil_yds, total_cost);
    return msg;
}

}(pc.id);
            if (pit == piece_map.end()) continue;
            int64_t add = std::max<int64_t>(0, std::min<int64_t>(pit->second, pc.quantity - pc.completed_qty));
            if (add > 0) {
                pc.completed_qty += add;
                total_pcs_done += add;
                double sqft = ((pc.width * pc.height) / 144.0) * static_cast<double>(add);
                color_sqft[pc.color] += sqft;
                new_logs.push_back({
                    st.next_id++, jid, jit->job_number, pc.color, add, sqft, 0, now_ms, actor, 0.0
                });
            }
        }
    }

    double total_sqft = 0.0;
    for (const auto& [col, sf] : color_sqft) total_sqft += sf;
    double mdf_used = std::round((total_sqft / 32.0) * 100.0) / 100.0;
    double foil_yds = 3.0; 
    double total_cost = 0.0;

    if (mdf_used > 0.0) {
        for (auto& iv : st.inventory) {
            std::string cat = iv.category;
            std::transform(cat.begin(), cat.end(), cat.begin(), ::tolower);
            if (cat == "mdf sheets" && iv.quantity > 0.0) {
                if (iv.initial_quantity <= 0.0) iv.initial_quantity = iv.quantity;
                total_cost += mdf_used * std::max(0.0, iv.unit_cost);
                iv.quantity = std::round(std::max(0.0, iv.quantity - mdf_used) * 100.0) / 100.0;
                iv.updated_at = today;
                break;
            }
        }
    }

    if (total_sqft > 0.0) {
        for (const auto& [col, sf] : color_sqft) {
            double yds_for_col = foil_yds * (sf / total_sqft);
            std::string col_low = col;
            std::transform(col_low.begin(), col_low.end(), col_low.begin(), ::tolower);
            for (auto& iv : st.inventory) {
                std::string cat = iv.category;
                std::string nm = iv.name;
                std::transform(cat.begin(), cat.end(), cat.begin(), ::tolower);
                std::transform(nm.begin(), nm.end(), nm.begin(), ::tolower);
                if (cat == "thermofoil rolls" && !col_low.empty() && (nm == col_low || nm.find(col_low) != std::string::npos)) {
                    if (iv.initial_quantity <= 0.0) iv.initial_quantity = iv.quantity;
                    std::string u = iv.unit;
                    std::transform(u.begin(), u.end(), u.begin(), ::tolower);
                    bool is_yds = (u.find("yd") != std::string::npos || u.find("yard") != std::string::npos);
                    double deduct = is_yds ? yds_for_col : (yds_for_col / 100.0);
                    total_cost += deduct * std::max(0.0, iv.unit_cost);
                    iv.quantity = std::round(std::max(0.0, iv.quantity - deduct) * 100.0) / 100.0;
                    iv.updated_at = today;
                    break;
                }
            }
        }
    }

    total_cost = std::round(total_cost * 100.0) / 100.0;
    if (!new_logs.empty()) {
        new_logs[0].tables_count = 1;
        new_logs[0].material_cost = total_cost;
    }
    for (auto& lg : new_logs) st.run_logs.push_back(std::move(lg));

    save_store_db(db_path, st);

    char msg[160];
    std::snprintf(msg, sizeof(msg), "Table #%d ran! %lld pcs done • MDF: %.2f sheets • Foil: %.1f yds • Cost: $%.2f",
                  bed.num, (long long)total_pcs_done, mdf_used, foil_yds, total_cost);
    return msg;
}

}
