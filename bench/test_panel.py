import unittest

import budget
import panel


class PanelScript(unittest.TestCase):
    def test_the_panel_opens_with_enter_moves_with_j_then_J_then_K_and_closes_with_enter(self):
        names = [name for name, _ in panel.script()]

        self.assertEqual(names[0], "Enter")
        self.assertEqual(names[-1], "Enter")
        self.assertEqual(names[1:-1], ["j"] * panel.MOVES + ["J"] * panel.MOVES + ["K"] * panel.MOVES)


class LoadingScript(unittest.TestCase):
    def test_the_panel_opens_with_enter_then_moves_with_j(self):
        names = [name for name, _ in panel.loading_script()]

        self.assertEqual(names, ["Enter"] + ["j"] * panel.LOADING_MOVES)


class PanelBudget(unittest.TestCase):
    def test_every_key_including_enter_has_a_16_ms_budget_and_the_failure_names_the_key(self):
        self.assertEqual(budget.panel_over_budget([("Enter", 15.0), ("J", 15.9)]), [])

        failures = budget.panel_over_budget([("Enter", 20.0), ("J", 30.0), ("K", None)])

        self.assertEqual(len(failures), 3)
        self.assertIn("panel key Enter took 20.0 ms, over 16 ms", failures[0])
        self.assertIn("panel key J", failures[1])
        self.assertIn("panel key K got no frame", failures[2])


if __name__ == "__main__":
    unittest.main()
