import unittest

import panel


class PanelScript(unittest.TestCase):
    def test_the_panel_opens_with_enter_moves_with_j_then_J_then_K_and_closes_with_enter(self):
        names = [name for name, _ in panel.script()]

        self.assertEqual(names[0], "Enter")
        self.assertEqual(names[-1], "Enter")
        self.assertEqual(names[1:-1], ["j"] * panel.MOVES + ["J"] * panel.MOVES + ["K"] * panel.MOVES)


if __name__ == "__main__":
    unittest.main()
