#pragma once
#include <algorithm>
#include <cmath>
#include <string>
#include <vector>

namespace thermo {

struct SupportBox {
    double x = 0.0;
    double y = 0.0;
    double female_len = 0.0;
    double male_nom = 0.0;
};

struct SupportVariant {
    bool f_along_h = true;
    std::vector<SupportBox> boxes;
    double w = 0.0;
    double h = 0.0;
};

struct NestedPart {
    std::string id;
    int job_id = 0;
    std::string job_num;
    int piece_id = 0;
    std::string color;
    bool grain = false;
    bool vgrain = false;
    double x = 2.0;
    double y = 2.0;
    double w = 0.0;
    double h = 0.0;
    std::vector<SupportVariant> variants;
    size_t variant_idx = 0;
    bool rotated = false;
};

struct NestedBed {
    int num = 1;
    std::vector<NestedPart> placed;
};

inline double round_half(double v) {
    return std::max(0.5, std::round(v * 2.0) / 2.0);
}

inline double sup_span(double r) {
    return std::max(2.0, std::round((r - 0.5) * 2.0) / 2.0);
}

inline std::vector<std::vector<double>> exact_splits(double total, double min_p, double max_p) {
    double target = round_half(total);
    double lo = std::min(target, round_half(min_p));
    double hi = round_half(max_p);
    std::vector<std::vector<double>> out;

    auto push_unique = [&](const std::vector<double>& v) {
        if (std::find(out.begin(), out.end(), v) == out.end()) {
            out.push_back(v);
        }
    };

    if (target >= lo - 1e-4 && target <= hi + 1e-4) {
        push_unique({target});
    }

    double half = round_half(target / 2.0);
    for (double a = half; a <= hi + 1e-4; a = round_half(a + 0.5)) {
        double b = round_half(target - a);
        if (b >= lo - 1e-4 && b <= hi + 1e-4) {
            push_unique({a, b});
        }
    }

    if (out.empty()) {
        double third = round_half(target / 3.0);
        for (double p1 = third; p1 <= hi + 1e-4 && out.size() < 16; p1 = round_half(p1 + 0.5)) {
            double rem = round_half(target - p1);
            for (double p2 = round_half(rem / 2.0); p2 <= hi + 1e-4 && out.size() < 16; p2 = round_half(p2 + 0.5)) {
                double p3 = round_half(rem - p2);
                if (p3 >= lo - 1e-4 && p3 <= hi + 1e-4) {
                    push_unique({p1, p2, p3});
                }
            }
        }
    }

    if (out.empty()) push_unique({target});
    if (out.size() > 16) out.resize(16);
    return out;
}
inline std::vector<SupportVariant> generate_variants(double target_w, double target_h) {
    std::vector<SupportVariant> list;
    std::vector<bool> dirs = (target_h >= target_w) ? std::vector<bool>{true, false}
                                                  : std::vector<bool>{false, true};

    for (bool f_along_h : dirs) {
        double f_tot = f_along_h ? target_h : target_w;
        double m_tot = f_along_h ? target_w : target_h;
        double min_f = std::min(f_tot, 6.0);
        double min_m = std::min(m_tot, 6.0);

        auto f_splits = exact_splits(f_tot, min_f, 30.5);
        auto m_splits = exact_splits(m_tot, min_m, 23.5);

        std::erase_if(f_splits, [&](const auto& arr) {
            return std::any_of(arr.begin(), arr.end(), [&](double v) { return v < min_f - 1e-4 || v > 30.5 + 1e-4; });
        });
        std::erase_if(m_splits, [&](const auto& arr) {
            return std::any_of(arr.begin(), arr.end(), [&](double v) { return v < min_m - 1e-4 || v > 23.5 + 1e-4; });
        });

        for (const auto& f_arr : f_splits) {
            for (const auto& m_arr : m_splits) {
                if (list.size() >= 32) break;
                std::vector<SupportBox> boxes;
                if (f_along_h) {
                    double cy = 0.0;
                    for (double fl : f_arr) {
                        double cx = 0.0;
                        for (double mn : m_arr) {
                            boxes.push_back({cx, cy, fl, mn});
                            cx = round_half(cx + mn);
                        }
                        cy = round_half(cy + fl);
                    }
                } else {
                    double cy = 0.0;
                    for (double mn : m_arr) {
                        double cx = 0.0;
                        for (double fl : f_arr) {
                            boxes.push_back({cx, cy, fl, mn});
                            cx = round_half(cx + fl);
                        }
                        cy = round_half(cy + mn);
                    }
                }
                list.push_back({f_along_h, std::move(boxes), target_w, target_h});
            }
        }
    }

    if (list.empty()) {
        list.push_back({
            target_h >= target_w,
            {{0.0, 0.0, std::max(target_w, target_h), std::min(target_w, target_h)}},
            target_w,
            target_h
        });
    }
    return list;
}

inline bool bed_spot_valid(const std::vector<NestedPart>& placed, double x, double y, double w, double h, const std::string& ignore_id = "") {
    constexpr double BED_W = 100.0, BED_H = 46.0, BORDER = 2.0, GAP = 2.75;
    if (x < BORDER - 1e-3 || y < BORDER - 1e-3 || x + w > BED_W - BORDER + 1e-3 || y + h > BED_H - BORDER + 1e-3) {
        return false;
    }
    for (const auto& o : placed) {
        if (!ignore_id.empty() && o.id == ignore_id) continue;
        if (x < o.x + o.w + GAP - 1e-3 && x + w + GAP - 1e-3 > o.x &&
            y < o.y + o.h + GAP - 1e-3 && y + h + GAP - 1e-3 > o.y) {
            return false;
        }
    }
    return true;
}

inline bool find_bed_spot(const std::vector<NestedPart>& placed, double w, double h, double& out_x, double& out_y) {
    constexpr double BED_W = 100.0, BED_H = 46.0, BORDER = 2.0, STEP = 0.25;
    for (double y = BORDER; y <= BED_H - BORDER - h + 1e-3; y += STEP) {
        for (double x = BORDER; x <= BED_W - BORDER - w + 1e-3; x += STEP) {
            if (bed_spot_valid(placed, x, y, w, h)) {
                out_x = std::round(x * 4.0) / 4.0;
                out_y = std::round(y * 4.0) / 4.0;
                return true;
            }
        }
    }
    return false;
}

struct AutoNestCandidate {
    int job_id = 0;
    std::string job_num;
    int piece_id = 0;
    std::string color;
    double w = 0.0;
    double h = 0.0;
    int rem = 0;
    bool grain = false;
    bool vgrain = false;
};

inline int auto_nest_tables(
    std::vector<NestedBed>& beds,
    std::string& locked_color,
    const std::vector<AutoNestCandidate>& candidates
) {
    std::vector<AutoNestCandidate> items;
    for (const auto& c : candidates) {
        if (c.rem <= 0) continue;
        if (locked_color.empty() && !c.color.empty()) {
            locked_color = c.color;
        }
        if (!locked_color.empty() && c.color != locked_color) continue;
        int count = std::min(c.rem, 500);
        for (int i = 0; i < count; ++i) items.push_back(c);
    }

    std::sort(items.begin(), items.end(), [](const auto& a, const auto& b) {
        double area_a = a.w * a.h, area_b = b.w * b.h;
        if (std::abs(area_a - area_b) > 1e-4) return area_a > area_b;
        return std::max(a.w, a.h) > std::max(b.w, b.h);
    });

    auto is_like = [](const AutoNestCandidate& a, const AutoNestCandidate& b) {
        constexpr double TOL = 0.501;
        if (std::abs(a.w - b.w) <= TOL && std::abs(a.h - b.h) <= TOL) return true;
        bool rot_a = !a.grain || a.vgrain;
        bool rot_b = !b.grain || b.vgrain;
        return (rot_a || rot_b) && std::abs(a.w - b.h) <= TOL && std::abs(a.h - b.w) <= TOL;
    };

    std::vector<std::vector<AutoNestCandidate>> clusters;
    for (const auto& it : items) {
        auto grp_it = std::find_if(clusters.begin(), clusters.end(), [&](const auto& g) {
            return is_like(g[0], it);
        });
        if (grp_it != clusters.end()) grp_it->push_back(it);
        else clusters.push_back({it});
    }

    std::sort(clusters.begin(), clusters.end(), [](const auto& g1, const auto& g2) {
        return (g1[0].w * g1[0].h) > (g2[0].w * g2[0].h);
    });

    int placed_count = 0;
    static int seq = 1000;

    for (const auto& grp : clusters) {
        std::vector<size_t> grp_beds;
        for (const auto& it : grp) {
            ++seq;
            bool can_rot = !it.grain || it.vgrain;
            bool placed_ok = false;

            std::vector<size_t> order = grp_beds;
            for (size_t bi = 0; bi < beds.size(); ++bi) {
                if (std::find(order.begin(), order.end(), bi) == order.end()) order.push_back(bi);
            }

            for (size_t bi : order) {
                double x = 2.0, y = 2.0;
                if (find_bed_spot(beds[bi].placed, it.w, it.h, x, y)) {
                    beds[bi].placed.push_back({
                        "auto_" + std::to_string(seq), it.job_id, it.job_num, it.piece_id,
                        it.color, it.grain, it.vgrain, x, y, it.w, it.h,
                        generate_variants(it.w, it.h), 0, false
                    });
                    if (std::find(grp_beds.begin(), grp_beds.end(), bi) == grp_beds.end()) grp_beds.push_back(bi);
                    placed_ok = true;
                    ++placed_count;
                    break;
                }
                if (can_rot && find_bed_spot(beds[bi].placed, it.h, it.w, x, y)) {
                    beds[bi].placed.push_back({
                        "auto_" + std::to_string(seq), it.job_id, it.job_num, it.piece_id,
                        it.color, it.grain, it.vgrain, x, y, it.h, it.w,
                        generate_variants(it.w, it.h), 0, true
                    });
                    if (std::find(grp_beds.begin(), grp_beds.end(), bi) == grp_beds.end()) grp_beds.push_back(bi);
                    placed_ok = true;
                    ++placed_count;
                    break;
                }
            }

            if (!placed_ok) {
                NestedBed nb;
                nb.num = static_cast<int>(beds.size()) + 1;
                double x = 2.0, y = 2.0;
                if (find_bed_spot(nb.placed, it.w, it.h, x, y)) {
                    nb.placed.push_back({
                        "auto_" + std::to_string(seq), it.job_id, it.job_num, it.piece_id,
                        it.color, it.grain, it.vgrain, x, y, it.w, it.h,
                        generate_variants(it.w, it.h), 0, false
                    });
                    beds.push_back(std::move(nb));
                    grp_beds.push_back(beds.size() - 1);
                    ++placed_count;
                }
            }
        }
    }

    for (size_t i = 0; i < beds.size(); ++i) beds[i].num = static_cast<int>(i) + 1;
    return placed_count;
}

} 
