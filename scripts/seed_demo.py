#!/usr/bin/env python3
"""Seed a sandboxed LayerBidder database with demo data for screenshots.

Usage:
    seed_demo.py <sandbox-dir>

The sandbox is a throwaway HOME-like tree; the database is expected at
``<sandbox>/share/layer-bidder/layerbidder.db`` and its schema must
already exist (run ``layerbidder --db-check`` with the same
``XDG_DATA_HOME`` first).

Everything is written in English (the screenshots are taken with the UI
language set to English) and every number is computed from the same
formulas the app uses, so the demo looks internally consistent.
"""

from __future__ import annotations

import json
import pathlib
import sqlite3
import sys

WASTE_RATE = 5.0
PROFIT_RATE = 30.0
ELECTRICITY_PRICE = 0.15

PRINTERS = [
    # id, name, power_w, purchase, lifetime_h, amortization %
    (1, "Bambu Lab X1 Carbon", 350.0, 1450.0, 12000.0, 100.0),
    (2, "Prusa MK4S", 240.0, 900.0, 10000.0, 100.0),
]

FILAMENTS = [
    # id, name, material, price/kg, spool g, density, color
    (1, "PLA Basic White", "PLA", 24.99, 1000.0, 1.24, "#F2F2F2"),
    (2, "PETG Red", "PETG", 27.50, 1000.0, 1.27, "#D32F2F"),
    (3, "ASA Black", "ASA", 31.90, 750.0, 1.07, "#1B1B1B"),
]

PRINTS = [
    # id, title, printer_id, duration_h, 3mf, notes, created, [(filament_id, g, purge_g)]
    (1, "Vase 20 cm", 1, 6.5, "vase-20cm.3mf", "BambuStudio", "2026-12-18 09:15:00",
     [(1, 180.0, 12.0)]),
    (2, "Phone stand", 2, 2.25, "phone-stand.3mf", "PrusaSlicer", "2026-12-19 14:30:00",
     [(2, 85.0, 5.0)]),
    (3, "Gearbox cover", 1, 4.0, "gearbox-cover.3mf", "OrcaSlicer", "2026-12-20 10:05:00",
     [(3, 120.0, 8.0)]),
    (4, "Workshop sign", 1, 9.75, "workshop-sign.3mf", "BambuStudio", "2026-12-20 16:45:00",
     [(1, 210.0, 15.0), (2, 40.0, 3.0)]),
]

QUOTES = [
    # id, title, customer, print_id, profit %, discount %, created
    (1, "Vase 20 cm — Acme Studio", "Acme Studio", 1, 35.0, 10.0, "2026-12-20 11:00:00"),
    (2, "Workshop sign — Café Nova", "Café Nova", 4, 40.0, 5.0, "2026-12-20 15:30:00"),
]


def trace_entry(name: str, label: str, expression: str, value: float) -> dict:
    return {"name": name, "label": label, "expression": expression, "value": value}


def price_snapshot(
    printer: tuple,
    used: list[tuple],
    duration_h: float,
    profit_rate: float,
    discount_rate: float,
) -> dict:
    """CalculationResult JSON exactly as the app would store it."""
    _, _, power, purchase, lifetime, amort_rate = printer
    filaments = {f[0]: f for f in FILAMENTS}

    filament_cost = sum(g / 1000.0 * filaments[fid][3] for fid, g, _ in used)
    waste_cost = (
        sum(purge / 1000.0 * filaments[fid][3] for fid, _, purge in used)
        + filament_cost * WASTE_RATE / 100.0
    )
    electricity = power / 1000.0 * duration_h * ELECTRICITY_PRICE
    amortization = purchase * (amort_rate / 100.0) * (duration_h / lifetime)
    total = filament_cost + waste_cost + electricity + amortization
    profit = total * profit_rate / 100.0
    selling = total + profit
    discount = selling * discount_rate / 100.0
    final = selling - discount

    values = {
        "duration_hours": duration_h,
        "electricity_price": ELECTRICITY_PRICE,
        "profit_rate": profit_rate,
        "discount_rate": discount_rate,
        "waste_rate": WASTE_RATE,
        "filament_cost": filament_cost,
        "waste_cost": waste_cost,
        "electricity_cost": electricity,
        "amortization_cost": amortization,
        "total_cost": total,
        "profit_amount": profit,
        "selling_price": selling,
        "discount_amount": discount,
        "final_price": final,
    }
    trace = [
        trace_entry("filament_cost", "Filament cost",
                    "filament_weight_kg * filament_price_per_kg", filament_cost),
        trace_entry("waste_cost", "Waste/purge cost",
                    "(purge_waste_g / 1000) * filament_price_per_kg + filament_cost * waste_rate / 100",
                    waste_cost),
        trace_entry("electricity_cost", "Electricity cost",
                    "(power_watts / 1000) * duration_hours * electricity_price", electricity),
        trace_entry("amortization_cost", "Amortization cost",
                    "printer_purchase_price * (amortization_rate / 100) * (duration_hours / printer_lifetime_hours)",
                    amortization),
        trace_entry("total_cost", "Total print cost (excluding profit)",
                    "filament_cost + waste_cost + electricity_cost + amortization_cost", total),
        trace_entry("profit_amount", "Profit amount", "total_cost * profit_rate / 100", profit),
        trace_entry("selling_price", "Suggested selling price",
                    "total_cost + profit_amount", selling),
        trace_entry("discount_amount", "Discount amount",
                    "selling_price * discount_rate / 100", discount),
        trace_entry("final_price", "Quote price (after discount)",
                    "selling_price - discount_amount", final),
    ]
    return {"values": values, "trace": trace}


def main() -> int:
    sandbox = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/opencode/ll-shots")
    db_path = sandbox / "share" / "layer-bidder" / "layerbidder.db"
    if not db_path.exists():
        print(f"veritabanı yok: {db_path} (önce --db-check çalıştırın)", file=sys.stderr)
        return 1

    con = sqlite3.connect(db_path)
    con.execute("PRAGMA foreign_keys = ON")
    printers = {p[0]: p for p in PRINTERS}
    filaments = {f[0]: f for f in FILAMENTS}

    with con:
        for table in ("quotes", "print_filaments", "prints", "filaments", "printers"):
            con.execute(f"DELETE FROM {table}")

        for p in PRINTERS:
            con.execute(
                "INSERT INTO printers (id, name, power_watts, purchase_price,"
                " lifetime_hours, amortization_rate) VALUES (?, ?, ?, ?, ?, ?)",
                p,
            )
        for f in FILAMENTS:
            con.execute(
                "INSERT INTO filaments (id, name, material, price_per_kg,"
                " spool_grams, density_g_cm3, color) VALUES (?, ?, ?, ?, ?, ?, ?)",
                f,
            )

        print_snapshots: dict[int, dict] = {}
        for pid, title, printer_id, duration, src, notes, created, used in PRINTS:
            calc = price_snapshot(printers[printer_id], used, duration, PROFIT_RATE, 0.0)
            print_snapshots[pid] = calc
            con.execute(
                "INSERT INTO prints (id, title, printer_id, duration_hours,"
                " source_3mf, notes, calculation_json, created_at, updated_at)"
                " VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                (pid, title, printer_id, duration, src, notes,
                 json.dumps(calc, ensure_ascii=False), created, created),
            )
            for fid, grams, purge in used:
                con.execute(
                    "INSERT INTO print_filaments (print_id, filament_id,"
                    " filament_name, weight_g, purge_waste_g, price_per_kg)"
                    " VALUES (?, ?, ?, ?, ?, ?)",
                    (pid, fid, filaments[fid][1], grams, purge, filaments[fid][3]),
                )

        for qid, title, customer, print_id, profit, discount, created in QUOTES:
            printer_id = next(p[2] for p in PRINTS if p[0] == print_id)
            used = next(p[7] for p in PRINTS if p[0] == print_id)
            duration = next(p[3] for p in PRINTS if p[0] == print_id)
            calc = price_snapshot(printers[printer_id], used, duration, profit, discount)
            con.execute(
                "INSERT INTO quotes (id, title, customer, print_id, discount_rate,"
                " calculation_json, created_at, updated_at)"
                " VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                (qid, title, customer, print_id, discount,
                 json.dumps(calc, ensure_ascii=False), created, created),
            )

        settings = {
            "language": "en",
            "currency": "USD",
            "electricity_price": str(ELECTRICITY_PRICE),
            "waste_rate": str(WASTE_RATE),
            "profit_rate": str(PROFIT_RATE),
            "theme": "light",
            "company_name": "LayerBidder Workshop",
            "company_address": "42 Maker Street, Portland",
            "company_tax_id": "12-3456789",
            "company_phone": "+1 555 0100",
            "company_email": "hello@layerbidder.example",
        }
        for key, value in settings.items():
            con.execute(
                "INSERT INTO settings (key, value) VALUES (?, ?)"
                " ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                (key, value),
            )

    counts = {
        t: con.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0]
        for t in ("printers", "filaments", "prints", "quotes")
    }
    con.close()
    print("demo veri hazır:", counts)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
