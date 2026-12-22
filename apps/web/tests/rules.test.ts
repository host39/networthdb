import { expect, test } from "@rstest/core";
import {
  ACTIONS,
  actionWords,
  conditionWords,
  fieldsOf,
  IncompleteRule,
  newStep,
  readCondition,
  readStep,
  SUBJECTS,
  writeCondition,
  writeStep,
} from "@web/utils/rules";

const names: Record<string, string> = {
  food: "Food & Dining",
  delivery: "Food & Dining › Food Delivery",
  home: "Home",
  card: "HDFC Regalia Gold",
};
const name = (id: string) => names[id] ?? "Deleted";

const contains = (value: string) => ({ type: "description_contains", value });

test("a rule comes back from the form as it went in", () => {
  const when = {
    op: "and",
    items: [
      contains("RENT"),
      { type: "amount_between", min: 3000000, max: 3000050 },
      { type: "date_weekday_is", weekday: 7 },
      { op: "or", items: [{ type: "has_no_tags" }, { type: "tag_is", tagId: "home" }] },
    ],
  };
  expect(writeCondition(readCondition(when))).toEqual(when);
  const actions = [
    { type: "set_category", categoryId: "food" },
    { type: "set_tags", tagIds: ["home", "trip"] },
    { type: "replace_in_description", find: "UPI" },
    { type: "delete_transaction" },
  ];
  expect(actions.map(readStep).map(writeStep)).toEqual(actions);
  // The editor always shows a group.
  expect(writeCondition(readCondition(contains("X")))).toEqual({
    op: "and",
    items: [contains("X")],
  });
});

test("an empty field stops the rule from being saved", () => {
  const steps = [...SUBJECTS.flatMap((subject) => subject.tests), ...ACTIONS];
  for (const { type } of steps.filter((step) => fieldsOf(step.type).length > 0)) {
    expect(() => writeStep(newStep(type))).toThrow(IncompleteRule);
  }
  expect(() => writeCondition({ key: 1, op: "and", items: [] })).toThrow(IncompleteRule);
});

test("conditions read as sentences", () => {
  const either = { op: "or", items: [contains("SWIGGY"), contains("ZOMATO")] };
  expect(conditionWords(either, name)).toBe("Description contains SWIGGY or ZOMATO");
  const rent = { op: "and", items: [{ type: "amount_exactly", amount: 3000000 }, either] };
  expect(conditionWords(rent, name)).toBe(
    "Amount is exactly ₹30,000 and description contains SWIGGY or ZOMATO"
  );
  const mixed = {
    op: "and",
    items: [contains("A"), { op: "or", items: [contains("B"), { type: "has_no_tags" }] }],
  };
  expect(conditionWords(mixed, name)).toBe(
    "Description contains A and (description contains B or tags are not set)"
  );
});

test("actions read as a list", () => {
  const actions = [
    { type: "set_destination_system", accountType: "expense" },
    { type: "set_category", categoryId: "food", subcategoryId: "delivery" },
    { type: "add_tag", tagId: "home" },
    { type: "set_destination_account", accountId: "card" },
  ];
  expect(actionWords(actions, name)).toBe(
    "Set to Expense · Food & Dining › Food Delivery · Tag Home · Set Destination to HDFC Regalia Gold"
  );
});
