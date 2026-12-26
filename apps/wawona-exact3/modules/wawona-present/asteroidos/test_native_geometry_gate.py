#!/usr/bin/env python3
import unittest
from native_geometry_gate import measured_viewport,has_testable_letterbox

class NativeGeometryGate(unittest.TestCase):
    def test_vertical_margin(self):
        rect=measured_viewport('actual native product frame viewport QRectF(0,60 240x180) capture "product-pointer"', 'product-pointer')
        self.assertEqual(rect,(0,60,240,180))
        self.assertTrue(has_testable_letterbox(rect))
    def test_horizontal_margin(self):
        self.assertTrue(has_testable_letterbox((35,96,170,108)))
    def test_exact_ratio(self):
        self.assertFalse(has_testable_letterbox((0,0,240,160)))
    def test_duplicate_refusal(self):
        line='actual native product frame viewport QRectF(0,60 240x180) capture "product-pointer"'
        with self.assertRaises(ValueError):measured_viewport(line+"\n"+line,'product-pointer')
    def test_fractional_refusal(self):
        with self.assertRaises(ValueError):measured_viewport('actual native product frame viewport QRectF(0.5,0 20x20) capture "product-pointer"','product-pointer')
    def test_missing_refusal(self):
        with self.assertRaises(ValueError):measured_viewport('','product-pointer')

if __name__=="__main__":unittest.main()
