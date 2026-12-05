import { describe, expect, it } from "vitest";
import type { CalEvent } from "@/lib/types";
import { dueReminders, layoutDay, monthGrid, onDay, rangeFor, shift, startOfWeek, weekDays } from "./cal";

const ev = (p: Partial<CalEvent>): CalEvent => ({
  key: p.key ?? "a1", entry: "appointment", kind: "interview", title: "T", start: "2027-01-12T10:00", end: null, all_day: false, location: "",
  application_id: null, ref_id: 1, source: "local", read_only: false, prep_minutes: null, reminder_minutes: null, done: false, ...p,
});

describe("Kalender-Raster", () => {
  it("beginnt am Montag und umfasst 6 Wochen", () => {
    const g = monthGrid(new Date(2027, 0, 15));
    expect(g).toHaveLength(42);
    expect(g[0].getDay()).toBe(1);
    expect(g[0].getDate()).toBe(28); // Mo 28.12.2026
    expect(startOfWeek(new Date(2027, 0, 17)).getDate()).toBe(11); // Sonntag → Montag davor
    expect(weekDays(new Date(2027, 0, 13)).map((d) => d.getDate())).toEqual([11, 12, 13, 14, 15, 16, 17]);
  });
  it("liefert Abfragebereiche und blättert", () => {
    expect(rangeFor("month", new Date(2027, 0, 15))).toEqual({ from: "2026-12-28", to: "2027-02-08" });
    expect(rangeFor("day", new Date(2027, 0, 31))).toEqual({ from: "2027-01-31", to: "2027-02-01" });
    expect(shift("month", new Date(2027, 0, 31), 1).getMonth()).toBe(1);
  });
});

describe("Tageslayout", () => {
  it("legt überlappende Termine nebeneinander und beachtet Vorbereitung", () => {
    const day = new Date(2027, 0, 12);
    const placed = layoutDay(
      [
        ev({ key: "a", start: "2027-01-12T10:00", end: "2027-01-12T11:00", prep_minutes: 30 }),
        ev({ key: "b", start: "2027-01-12T10:30" }),
        ev({ key: "c", start: "2027-01-12T13:00" }),
        ev({ key: "d", start: "2027-01-12T00:00", all_day: true }),
      ],
      day,
    );
    expect(placed.map((p) => [p.event.key, p.lane, p.lanes])).toEqual([["a", 0, 2], ["b", 1, 2], ["c", 0, 1]]);
    expect(placed[0]).toMatchObject({ top: 600, height: 60, prep: 30 });
  });
  it("berücksichtigt mehrtägige Einträge", () => {
    const multi = ev({ start: "2027-01-11T22:00", end: "2027-01-12T02:00" });
    expect(onDay([multi], new Date(2027, 0, 12))).toHaveLength(1);
    const p = layoutDay([multi], new Date(2027, 0, 12))[0];
    expect([p.top, p.height]).toEqual([0, 120]);
  });
});

describe("Erinnerungen", () => {
  it("meldet nur neu fällige Erinnerungen", () => {
    const e = ev({ start: "2027-01-12T10:00", reminder_minutes: 30 });
    expect(dueReminders([e], new Date(2027, 0, 12, 9, 20), new Date(2027, 0, 12, 9, 31))).toHaveLength(1);
    expect(dueReminders([e], new Date(2027, 0, 12, 9, 31), new Date(2027, 0, 12, 9, 40))).toHaveLength(0);
    expect(dueReminders([ev({ reminder_minutes: null })], new Date(0), new Date(2030, 0, 1))).toHaveLength(0);
  });
});
