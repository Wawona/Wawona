from pathlib import Path
import re,sys,shutil
for arg in sys.argv[1:]:
 src=Path('..')/arg
 dst=Path('proof')/arg
 dst.mkdir(exist_ok=True)
 for f in src.glob("*.png"):
  shutil.copyfile(f,dst/f.name)
  def save(suffix, ext, pattern):
   raw=f.with_suffix(suffix)
   if not raw.is_file():return
   lines=[re.sub(r'0x[0-9a-f]+, ','',l.strip()) for l in raw.read_text().splitlines() if re.search(pattern,l)]
   (dst/(f.stem+ext)).write_text('\n'.join(lines)+'\n')
  save('.txt','.ax',r'Window \(Main\)|NavigationBar,|SearchField,|TabBar,|Keyboard,|Cell,|identifier: .(wwn.machines.row|settings-section|machine-add|inspector-|tab-|sidebar-|scope-|add-|edit-|BackButton|wawona-settings|catalog-rail)')
  save('.rows','.hierarchy',r'Wawona\.(ListRows|SceneControl|PlainTypographyLabel|SceneImageView)|UICollectionView|UIListContent|UICell|UICollection.*Cell|row UILabel |row UIImageView ')
 (dst/'exit').write_text(src.with_suffix('.exit').read_text())
 lines=[l.split('WawonaProductUITests.swift:')[-1] for l in src.with_suffix('.log').read_text().splitlines() if re.search(r'^Test Case|Tap "|Tap .*Button|Tap .*Cell|orientation changed|error:|App animations complete|TEST SUCCEEDED|TEST FAILED',l)]
 (dst/'tests.log').write_text('\n'.join(lines)+'\n')
