#pragma once
#include "calc.hpp"
#include "db.hpp"
#include <cmath>
#include <cstdio>
#include <fstream>
#include <numeric>
#include <string>
#include <vector>

namespace thermo {

struct DrawerDrillRow {
    double width = 0.0;
    double height = 0.0;
    int64_t quantity = 0;
    bool fits = false;
    std::string edge_offset_x;
    std::string center_y;
    std::string hole_1;
    std::string hole_2;
};

inline std::string to_frac(double dec) {
    int64_t w = static_cast<int64_t>(std::floor(dec));
    int64_t f = static_cast<int64_t>(std::llround((dec - static_cast<double>(w)) * 16.0));
    if (f == 0) return std::to_string(w) + "\"";
    if (f == 16) return std::to_string(w + 1) + "\"";
    int64_t d = std::gcd(f, int64_t{16});
    if (w > 0) {
        return std::to_string(w) + " " + std::to_string(f / d) + "/" + std::to_string(16 / d) + "\"";
    }
    return std::to_string(f / d) + "/" + std::to_string(16 / d) + "\"";
}

inline std::vector<DrawerDrillRow> compute_drawer_drills(const JobRecord& job, double handle_mm) {
    double sp = handle_mm / 25.4;
    std::vector<DrawerDrillRow> rows;
    for (const auto& d : job.pieces) {
        if (!d.is_drawer) continue;
        double l = std::max(d.width, d.height);
        double h = std::min(d.width, d.height);
        if (sp >= l) {
            rows.push_back({l, h, d.quantity, false, "", "", "", ""});
        } else {
            double ox = (l - sp) / 2.0;
            double cy = h / 2.0;
            rows.push_back({
                l, h, d.quantity, true,
                to_frac(ox), to_frac(cy),
                to_frac(ox) + ", " + to_frac(cy),
                to_frac(l - ox) + ", " + to_frac(cy)
            });
        }
    }
    return rows;
}

inline bool export_hinge_csv(const std::string& path, const JobRecord& job, double handle_mm) {
    std::ofstream out(path);
    if (!out.is_open()) return false;
    out << "Job Number,Job Name,Handle CC (mm),Drawer Width,Drawer Height,Qty,Fits,Edge Offset X,Center Y,Hole 1,Hole 2\n";
    for (const auto& r : compute_drawer_drills(job, handle_mm)) {
        out << "\"" << job.job_number << "\",\"" << job.job_name << "\"," << handle_mm << ","
            << r.width << "," << r.height << "," << r.quantity << ","
            << (r.fits ? "Yes" : "No") << ",\"" << r.edge_offset_x << "\",\""
            << r.center_y << "\",\"" << r.hole_1 << "\",\"" << r.hole_2 << "\"\n";
    }
    return true;
}

inline bool export_cutlist_csv(const std::string& path, const std::vector<NestedBed>& beds) {
    std::ofstream out(path);
    if (!out.is_open()) return false;
    out << "Table,Job #,Support W,Support H,Color,X,Y,M/F Breakdown\n";
    for (size_t i = 0; i < beds.size(); ++i) {
        for (const auto& p : beds[i].placed) {
            std::string mf = "Solid";
            if (!p.variants.empty()) {
                const auto& v = p.variants[p.variant_idx % p.variants.size()];
                mf = std::to_string(v.boxes.size()) + " box(es) F_along_H=" + (v.f_along_h ? "true" : "false");
            }
            out << (i + 1) << ",\"" << p.job_num << "\"," << p.w << "," << p.h
                << ",\"" << p.color << "\"," << p.x << "," << p.y << ",\"" << mf << "\"\n";
        }
    }
    return true;
}

}
