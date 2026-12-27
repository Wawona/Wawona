import unittest

from wl_shm_handshake_client import check_contacts, check_releases


def gesture(*events):
    return [{"type": kind, "id": tid} for kind, tid in events]


class HandshakeTests(unittest.TestCase):
    def test_drag(self):
        check_contacts(gesture(("down", 0), ("motion", 0), ("up", 0)), 1)

    def test_pinch(self):
        check_contacts(gesture(("down", 1), ("down", 2), ("motion", 1),
                               ("motion", 2), ("up", 2), ("up", 1)), 2)

    def test_bad_drag(self):
        for bad in [
            [("up", 1), ("motion", 1), ("down", 1)],
            [("down", 1), ("motion", 2), ("up", 1)],
            [("down", 1), ("up", 1)],
            [("down", 1), ("motion", 1), ("cancel", None)],
            [("down", 1), ("motion", 1), ("up", 1), ("down", 2)],
        ]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                check_contacts(gesture(*bad), 1)

    def test_sequential_or_duplicate_ids_are_not_multitouch(self):
        for second in (1, 2):
            with self.assertRaises(ValueError):
                check_contacts(gesture(("down", 1), ("motion", 1), ("up", 1),
                                       ("down", second), ("motion", second), ("up", second)), 2)

    def test_exact_release_set(self):
        a, b = {"buffer_id": 13}, {"buffer_id": 15}
        check_releases([a, b], [b, a])
        for wrong in ([a], [a, a], [a, b, b], [a, {"buffer_id": 17}]):
            with self.assertRaises(ValueError):
                check_releases([a, b], wrong)
