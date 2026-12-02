import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildDashboardDonutMetric,
  getCurrentSchoolWeek,
  jsDayToSchoolDayIndex,
} from './dashboardMetrics.ts';

test('dashboardMetrics : calcul de la semaine scolaire Lundi → Dimanche', () => {
  // Mercredi 2 décembre 2026
  const wed = new Date(2026, 11, 2);
  assert.equal(jsDayToSchoolDayIndex(wed), 2);
  const week = getCurrentSchoolWeek(wed);
  assert.equal(week.length, 7);
  assert.equal(week[0].shortLabel, 'Lun');
  assert.equal(week[0].dateNumber, 30);
  assert.equal(week[2].shortLabel, 'Mer');
  assert.equal(week[2].dateNumber, 2);
  assert.equal(week[2].isToday, true);
  assert.equal(week[6].shortLabel, 'Dim');
  assert.equal(week[6].isWeekendRest, true);
});

test('dashboardMetrics : donut recouvrement prioritaire puis repli répartition genre', () => {
  const fin = buildDashboardDonutMetric({ totalDue: 100000, totalPaid: 75000, girls: 12, boys: 8 });
  assert.equal(fin.mode, 'finance');
  assert.equal(fin.primaryPercent, 75);
  assert.equal(fin.secondaryPercent, 25);

  const gender = buildDashboardDonutMetric({ totalDue: 0, totalPaid: 0, girls: 30, boys: 20, totalStudents: 50 });
  assert.equal(gender.mode, 'gender');
  assert.equal(gender.primaryPercent, 60);
  assert.equal(gender.secondaryPercent, 40);

  const empty = buildDashboardDonutMetric({ totalStudents: 0 });
  assert.equal(empty.mode, 'empty');
});
