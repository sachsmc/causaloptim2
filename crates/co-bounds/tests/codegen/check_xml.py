"""Well-formedness check of the MathML exports (crates/co-bounds/tests/export.rs).

Usage: python3 check_xml.py FILE...  Exits 1 and names the file if one does not parse as XML or
contains no <math> element.
"""

import sys
import xml.dom.minidom

bad = 0
for path in sys.argv[1:]:
    try:
        doc = xml.dom.minidom.parse(path)
        if not doc.getElementsByTagName("math"):
            raise ValueError("no <math> element")
    except Exception as e:  # noqa: BLE001
        print(f"{path}: {e}")
        bad += 1
sys.exit(1 if bad else 0)
