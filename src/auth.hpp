#pragma once
#include "db.hpp"
#include "imgui.h"
#include <algorithm>
#include <cctype>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <curl/curl.h>
#include <map>
#include <openssl/crypto.h>
#include <openssl/evp.h>
#include <openssl/rand.h>
#include <openssl/sha.h>
#include <random>
#include <sstream>
#include <string>
#include <vector>

namespace thermo {

struct FailTracker {
    int count = 0;
    uint64_t locked_until_ms = 0;
};

struct AuthUiSession {
    bool authenticated = false;
    std::string username;
    std::string role = "operator";
    int mode = 0; // 0 = Login, 1 = Register, 2 = Reset Password

    char user_buf[64] = "";
    char pass_buf[128] = "";
    char conf_buf[128] = "";
    char pin_buf[16] = "";
    char rec_buf[64] = "";
    char cap_buf[16] = "";

    int cap_a = 7;
    int cap_b = 5;
    std::string error_msg;
    std::string info_msg;
    std::string issued_recovery_code;
    std::map<std::string, FailTracker> failures;

    void refresh_captcha() {
        static std::mt19937 rng(std::random_device{}());
        std::uniform_int_distribution<int> dist(2, 15);
        cap_a = dist(rng);
        cap_b = dist(rng);
        cap_buf[0] = '\0';
    }
};

inline uint64_t auth_now_ms() {
    return static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch()).count());
}

inline std::string bytes_to_hex(const unsigned char* data, size_t len) {
    static const char* lut = "0123456789abcdef";
    std::string out;
    out.reserve(len * 2);
    for (size_t i = 0; i < len; ++i) {
        out.push_back(lut[(data[i] >> 4) & 0xF]);
        out.push_back(lut[data[i] & 0xF]);
    }
    return out;
}

inline std::vector<unsigned char> hex_to_bytes(const std::string& hex) {
    std::vector<unsigned char> out;
    for (size_t i = 0; i + 1 < hex.size(); i += 2) {
        unsigned int byte = 0;
        std::sscanf(hex.substr(i, 2).c_str(), "%02x", &byte);
        out.push_back(static_cast<unsigned char>(byte));
    }
    return out;
}

inline std::string random_hex_str(size_t byte_len) {
    std::vector<unsigned char> buf(byte_len);
    RAND_bytes(buf.data(), static_cast<int>(byte_len));
    std::string h = bytes_to_hex(buf.data(), buf.size());
    OPENSSL_cleanse(buf.data(), buf.size());
    return h;
}

inline std::string hash_secret_pbkdf2(const std::string& secret, const std::string& salt_hex) {
    auto salt = hex_to_bytes(salt_hex);
    unsigned char out[32] = {0};
    PKCS5_PBKDF2_HMAC(
        secret.c_str(), static_cast<int>(secret.size()),
        salt.data(), static_cast<int>(salt.size()),
        100000, EVP_sha256(), 32, out
    );
    std::string res = bytes_to_hex(out, 32);
    OPENSSL_cleanse(out, sizeof(out));
    if (!salt.empty()) OPENSSL_cleanse(salt.data(), salt.size());
    return res;
}

inline bool ct_eq_str(const std::string& a, const std::string& b) {
    if (a.size() != b.size()) return false;
    return CRYPTO_memcmp(a.data(), b.data(), a.size()) == 0;
}

inline size_t curl_write_cb(void* contents, size_t size, size_t nmemb, void* userp) {
    size_t total = size * nmemb;
    static_cast<std::string*>(userp)->append(static_cast<char*>(contents), total);
    return total;
}

// K-anonymity SHA-1 Have I Been Pwned check (returns breach count, or -1 if offline)
inline int64_t check_hibp_pwned_cpp(const std::string& password) {
    unsigned char sha1_raw[SHA_DIGEST_LENGTH];
    SHA1(reinterpret_cast<const unsigned char*>(password.data()), password.size(), sha1_raw);
    std::string hex = bytes_to_hex(sha1_raw, SHA_DIGEST_LENGTH);
    for (char& c : hex) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));

    std::string prefix = hex.substr(0, 5);
    std::string suffix = hex.substr(5);
    std::string url = "https://pwnedpasswords.com" + prefix;

    CURL* curl = curl_easy_init();
    if (!curl) return -1;
    std::string resp_body;
    struct curl_slist* headers = nullptr;
    headers = curl_slist_append(headers, "Add-Padding: true");
    headers = curl_slist_append(headers, "User-Agent: ThermoCPP-Security-Gate");

    curl_easy_setopt(curl, CURLOPT_URL, url.c_str());
    curl_easy_setopt(curl, CURLOPT_HTTPHEADER, headers);
    curl_easy_setopt(curl, CURLOPT_WRITEFUNCTION, curl_write_cb);
    curl_easy_setopt(curl, CURLOPT_WRITEDATA, &resp_body);
    curl_easy_setopt(curl, CURLOPT_TIMEOUT, 6L);

    CURLcode res = curl_easy_perform(curl);
    long http_code = 0;
    curl_easy_getinfo(curl, CURLINFO_RESPONSE_CODE, &http_code);
    curl_slist_free_all(headers);
    curl_easy_cleanup(curl);

    if (res != CURLE_OK || http_code != 200) return -1;

    std::istringstream iss(resp_body);
    std::string line;
    while (std::getline(iss, line)) {
        auto colon = line.find(':');
        if (colon != std::string::npos) {
            std::string h_suf = line.substr(0, colon);
            while (!h_suf.empty() && (h_suf.back() == '\r' || h_suf.back() == ' ')) h_suf.pop_back();
            if (h_suf == suffix) {
                try {
                    return std::stoll(line.substr(colon + 1));
                } catch (...) {
                    return 1;
                }
            }
        }
    }
    return 0;
}
inline bool verify_captcha_ui(AuthUiSession& au) {
    std::string ans_s = au.cap_buf;
    if (ans_s.empty() || !std::all_of(ans_s.begin(), ans_s.end(), ::isdigit)) {
        au.error_msg = "CAPTCHA answer must be digits only.";
        au.refresh_captcha();
        return false;
    }
    if (std::stoi(ans_s) != (au.cap_a + au.cap_b)) {
        au.error_msg = "Incorrect math verification answer.";
        au.refresh_captcha();
        return false;
    }
    return true;
}

inline void handle_login_submit(ThermoStore& st, AuthUiSession& au) {
    au.error_msg.clear();
    if (!verify_captcha_ui(au)) return;

    std::string user = au.user_buf;
    std::string cred = au.pass_buf;
    if (user.empty() || cred.empty()) {
        au.error_msg = "Enter username and passphrase (or 5-digit Quick PIN).";
        au.refresh_captcha();
        return;
    }

    uint64_t now = auth_now_ms();
    auto& ft = au.failures[user];
    if (now < ft.locked_until_ms) {
        au.error_msg = "Locked. Try again in " + std::to_string((ft.locked_until_ms - now) / 1000 + 1) + "s.";
        au.refresh_captcha();
        return;
    }

    if (!st.raw_snapshot.contains("users") || !st.raw_snapshot["users"].is_array()) {
        au.error_msg = "No registered accounts found. Switch to Register.";
        au.refresh_captcha();
        return;
    }

    for (const auto& u : st.raw_snapshot["users"]) {
        std::string uname = u.value("username", "");
        if (uname.size() == user.size() &&
            std::equal(uname.begin(), uname.end(), user.begin(), [](char a, char b) { return std::tolower(a) == std::tolower(b); })) {
            std::string salt = u.value("salt_hex", "");
            std::string pass_hash = u.value("pass_hash_hex", "");
            std::string candidate_hash = hash_secret_pbkdf2(cred, salt);

            bool pass_ok = ct_eq_str(candidate_hash, pass_hash);
            bool pin_ok = false;
            if (!pass_ok && cred.size() == 5 && u.contains("pin_hash_hex") && u["pin_hash_hex"].is_string()) {
                pin_ok = ct_eq_str(candidate_hash, u["pin_hash_hex"].get<std::string>());
            }

            if (pass_ok || pin_ok) {
                au.failures.erase(user);
                au.authenticated = true;
                au.username = uname;
                au.role = u.value("role", "operator");
                OPENSSL_cleanse(au.pass_buf, sizeof(au.pass_buf));
                return;
            }
        }
    }

    ft.count++;
    if (ft.count >= 10) ft.locked_until_ms = now + 300000;
    else if (ft.count >= 5) ft.locked_until_ms = now + 60000;
    au.error_msg = "Invalid username or passphrase/PIN.";
    au.refresh_captcha();
}

inline void handle_register_submit(ThermoStore& st, const std::string& db_path, AuthUiSession& au) {
    au.error_msg.clear();
    if (!verify_captcha_ui(au)) return;

    std::string user = au.user_buf;
    std::string pass = au.pass_buf;
    std::string conf = au.conf_buf;
    std::string pin = au.pin_buf;

    if (user.size() < 3 || user.size() > 24 || !std::all_of(user.begin(), user.end(), [](char c) { return std::isalnum(c) || c == '_'; })) {
        au.error_msg = "Username must be 3-24 letters, numbers, or underscores.";
        au.refresh_captcha();
        return;
    }
    if (pass.size() < 12) {
        au.error_msg = "Passphrase must be at least 12 characters.";
        au.refresh_captcha();
        return;
    }
    if (pass != conf) {
        au.error_msg = "Passphrases do not match.";
        au.refresh_captcha();
        return;
    }
    if (!pin.empty() && (pin.size() != 5 || !std::all_of(pin.begin(), pin.end(), ::isdigit))) {
        au.error_msg = "Quick PIN must be 5 digits (or leave blank).";
        au.refresh_captcha();
        return;
    }

    int64_t pwned = check_hibp_pwned_cpp(pass);
    if (pwned > 0) {
        au.error_msg = "Passphrase appeared in " + std::to_string(pwned) + " data breaches (HIBP). Choose another.";
        au.refresh_captcha();
        return;
    }

    if (!st.raw_snapshot.contains("users") || !st.raw_snapshot["users"].is_array()) {
        st.raw_snapshot["users"] = json::array();
    }
    for (const auto& u : st.raw_snapshot["users"]) {
        std::string existing = u.value("username", "");
        if (existing.size() == user.size() &&
            std::equal(existing.begin(), existing.end(), user.begin(), [](char a, char b) { return std::tolower(a) == std::tolower(b); })) {
            au.error_msg = "That username is already registered.";
            au.refresh_captcha();
            return;
        }
    }

    std::string salt_hex = random_hex_str(16);
    std::string pass_hash_hex = hash_secret_pbkdf2(pass, salt_hex);
    std::string rec_code = "TH-" + random_hex_str(6);
    for (char& c : rec_code) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
    std::string rec_hash = hash_secret_pbkdf2(rec_code, salt_hex);

    std::time_t now = std::time(nullptr);
    char date_buf[16];
    std::strftime(date_buf, sizeof(date_buf), "%Y-%m-%d", std::localtime(&now));

    bool is_first = st.raw_snapshot["users"].empty();
    json new_user = {
        {"id", st.next_id++},
        {"username", user},
        {"salt_hex", salt_hex},
        {"pass_hash_hex", pass_hash_hex},
        {"pin_hash_hex", pin.empty() ? json(nullptr) : json(hash_secret_pbkdf2(pin, salt_hex))},
        {"recovery_code_hash", rec_hash},
        {"created_at", std::string(date_buf)},
        {"role", is_first ? "admin" : "operator"}
    };
    st.raw_snapshot["users"].push_back(new_user);
    save_store_db(db_path, st);

    au.issued_recovery_code = rec_code;
    au.authenticated = true;
    au.username = user;
    au.role = is_first ? "admin" : "operator";
    OPENSSL_cleanse(au.pass_buf, sizeof(au.pass_buf));
    OPENSSL_cleanse(au.conf_buf, sizeof(au.conf_buf));
}
inline void handle_reset_submit(ThermoStore& st, const std::string& db_path, AuthUiSession& au) {
    au.error_msg.clear();
    if (!verify_captcha_ui(au)) return;

    std::string user = au.user_buf;
    std::string rec = au.rec_buf;
    std::string pass = au.pass_buf;
    if (pass.size() < 12) {
        au.error_msg = "New passphrase must be at least 12 characters.";
        au.refresh_captcha();
        return;
    }

    int64_t pwned = check_hibp_pwned_cpp(pass);
    if (pwned > 0) {
        au.error_msg = "New passphrase appeared in " + std::to_string(pwned) + " breaches (HIBP). Choose another.";
        au.refresh_captcha();
        return;
    }

    if (st.raw_snapshot.contains("users") && st.raw_snapshot["users"].is_array()) {
        for (auto& u : st.raw_snapshot["users"]) {
            std::string uname = u.value("username", "");
            if (uname.size() == user.size() &&
                std::equal(uname.begin(), uname.end(), user.begin(), [](char a, char b) { return std::tolower(a) == std::tolower(b); })) {
                std::string old_salt = u.value("salt_hex", "");
                std::string old_rec_hash = u.value("recovery_code_hash", "");
                if (ct_eq_str(hash_secret_pbkdf2(rec, old_salt), old_rec_hash)) {
                    std::string new_salt = random_hex_str(16);
                    std::string new_rec = "TH-" + random_hex_str(6);
                    for (char& c : new_rec) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));

                    u["salt_hex"] = new_salt;
                    u["pass_hash_hex"] = hash_secret_pbkdf2(pass, new_salt);
                    u["recovery_code_hash"] = hash_secret_pbkdf2(new_rec, new_salt);
                    save_store_db(db_path, st);

                    au.issued_recovery_code = new_rec;
                    au.info_msg = "Passphrase reset! Save your new recovery code: " + new_rec;
                    au.mode = 0;
                    au.refresh_captcha();
                    OPENSSL_cleanse(au.pass_buf, sizeof(au.pass_buf));
                    return;
                }
            }
        }
    }
    au.error_msg = "Invalid username or recovery code.";
    au.refresh_captcha();
}

inline void render_auth_gate(ThermoStore& st, const std::string& db_path, AuthUiSession& au) {
    ImGuiIO& io = ImGui::GetIO();
    ImGui::SetNextWindowPos(ImVec2(io.DisplaySize.x * 0.5f, io.DisplaySize.y * 0.5f), ImGuiCond_Always, ImVec2(0.5f, 0.5f));
    ImGui::SetNextWindowSize(ImVec2(440, 0));
    ImGui::Begin("Operator Security Gate", nullptr, ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoCollapse | ImGuiWindowFlags_NoMove);

    ImGui::TextColored(ImVec4(0.90f, 0.75f, 0.48f, 1.0f), "THERMO.CPP — WORKSHOP SECURITY GATE");
    ImGui::TextDisabled("PBKDF2-SHA256 • Have I Been Pwned Audit • Captcha");
    ImGui::Separator();

    if (ImGui::Button("Sign In", ImVec2(130, 0))) { au.mode = 0; au.error_msg.clear(); }
    ImGui::SameLine();
    if (ImGui::Button("Register", ImVec2(130, 0))) { au.mode = 1; au.error_msg.clear(); }
    ImGui::SameLine();
    if (ImGui::Button("Reset Password", ImVec2(140, 0))) { au.mode = 2; au.error_msg.clear(); }

    ImGui::Spacing();
    ImGui::InputText("Operator Username", au.user_buf, sizeof(au.user_buf));

    if (au.mode == 0) {
        ImGui::InputText("Passphrase or 5-Digit PIN", au.pass_buf, sizeof(au.pass_buf), ImGuiInputTextFlags_Password);
    } else if (au.mode == 1) {
        ImGui::InputText("Passphrase (12+ chars)", au.pass_buf, sizeof(au.pass_buf), ImGuiInputTextFlags_Password);
        ImGui::InputText("Confirm Passphrase", au.conf_buf, sizeof(au.conf_buf), ImGuiInputTextFlags_Password);
        ImGui::InputText("Optional 5-Digit Quick PIN", au.pin_buf, sizeof(au.pin_buf), ImGuiInputTextFlags_CharsDecimal);
    } else {
        ImGui::InputText("Recovery Code (TH-...)", au.rec_buf, sizeof(au.rec_buf));
        ImGui::InputText("New Passphrase (12+ chars)", au.pass_buf, sizeof(au.pass_buf), ImGuiInputTextFlags_Password);
    }

    ImGui::Spacing();
    ImGui::TextColored(ImVec4(0.49f, 0.83f, 0.99f, 1.0f), "Security Check: What is %d + %d?", au.cap_a, au.cap_b);
    ImGui::SetNextItemWidth(120);
    ImGui::InputText("##CapAns", au.cap_buf, sizeof(au.cap_buf), ImGuiInputTextFlags_CharsDecimal);
    ImGui::SameLine();
    if (ImGui::Button("New Check")) au.refresh_captcha();

    if (!au.error_msg.empty()) {
        ImGui::Spacing();
        ImGui::TextColored(ImVec4(1.0f, 0.45f, 0.55f, 1.0f), "%s", au.error_msg.c_str());
    }
    if (!au.info_msg.empty()) {
        ImGui::Spacing();
        ImGui::TextColored(ImVec4(0.3f, 0.9f, 0.55f, 1.0f), "%s", au.info_msg.c_str());
    }

    ImGui::Spacing();
    if (au.mode == 0 && ImGui::Button("Authenticate & Enter Workshop", ImVec2(-1, 32))) {
        handle_login_submit(st, au);
    } else if (au.mode == 1 && ImGui::Button("Create Account & Check HIBP", ImVec2(-1, 32))) {
        handle_register_submit(st, db_path, au);
    } else if (au.mode == 2 && ImGui::Button("Verify Recovery Code & Reset", ImVec2(-1, 32))) {
        handle_reset_submit(st, db_path, au);
    }

    ImGui::End();
}

}
