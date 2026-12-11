"""Independent merge policy model, not Win32 rename or Rust execution."""
import dataclasses, pathlib, tempfile, unittest, os

@dataclasses.dataclass(frozen=True)
class File:
    content: bytes
    streams: tuple = ()
    stamp: int = 1
    attributes: int = 0
    compressed: bool = False
    ranges: tuple | None = None
    links: int = 1

def matches(actual, archived):
    return actual.links == 1 and actual == archived

def plan(original, alternate, archived):
    if original is None: return 'create'
    if matches(original, archived): return 'skip'
    if alternate is None: return 'preserve_both'
    if matches(alternate, archived): return 'skip_alternate'
    raise ValueError('occupied alternate')

def publish_model(stage, destination, verified):
    # Exclusive publication analog for independent policy, not native rename.
    if not verified: raise ValueError('incomplete stage')
    os.link(stage, destination)
    stage.unlink()

class Tests(unittest.TestCase):
    def test_metadata_and_stream_conflicts(self):
        archived=File(b'a')
        for diff in [dict(stamp=2),dict(attributes=1),dict(streams=(('zone',b'x'),)),dict(compressed=True),dict(ranges=((0,1),)),dict(links=2)]:
            self.assertEqual(plan(dataclasses.replace(archived,**diff),None,archived),'preserve_both')
    def test_exact_alternate_is_resumable(self):
        self.assertEqual(plan(File(b'b'),File(b'a'),File(b'a')),'skip_alternate')
        with self.assertRaises(ValueError): plan(File(b'b'),File(b'c'),File(b'a'))
    def test_conflict_appears_after_preview(self):
        with tempfile.TemporaryDirectory() as d:
            stage,dest=[pathlib.Path(d)/p for p in ('stage','dest')]
            stage.write_bytes(b'new');dest.write_bytes(b'original')
            with self.assertRaises(FileExistsError): publish_model(stage,dest,True)
            self.assertEqual(dest.read_bytes(),b'original');self.assertEqual(stage.read_bytes(),b'new')
    def test_incomplete_stage_not_published(self):
        with tempfile.TemporaryDirectory() as d:
            stage,dest=[pathlib.Path(d)/p for p in ('stage','dest')];stage.write_bytes(b'partial')
            with self.assertRaises(ValueError): publish_model(stage,dest,False)
            self.assertFalse(dest.exists())
    def test_verified_stage_is_published(self):
        with tempfile.TemporaryDirectory() as d:
            stage,dest=[pathlib.Path(d)/p for p in ('stage','dest')];stage.write_bytes(b'complete')
            publish_model(stage,dest,True)
            self.assertEqual(dest.read_bytes(),b'complete');self.assertFalse(stage.exists());self.assertEqual(dest.stat().st_nlink,1)

if __name__=='__main__': unittest.main()
