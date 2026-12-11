"""Independent sparse allocation policy checks, not Windows/Rust execution."""
import json
import unittest
import random


def validate(ranges, length):
    if type(length) is not int or not 0 <= length < 2**63 or len(ranges) > 4096:
        raise ValueError('limit')
    previous = None
    for start, stop in ranges:
        if any(type(v) is not int for v in (start, stop)) or not 0 <= start < stop <= length or (previous is not None and previous >= start):
            raise ValueError('invalid allocation interval')
        previous = stop


def verify_chunk(ranges, offset, data):
    cursor = offset
    end = offset + len(data)
    for start, stop in ranges:
        if stop <= cursor:
            continue
        if start >= end:
            break
        if start > cursor and any(data[cursor-offset:start-offset]):
            raise ValueError('nonzero sparse hole')
        cursor = max(cursor, min(stop, end))
    if cursor < end and any(data[cursor-offset:]):
        raise ValueError('nonzero sparse hole')


def holes(ranges, length):
    validate(ranges, length)
    at = 0
    result = []
    for start, stop in ranges:
        if start > at:
            result.append((at, start))
        at = stop
    if at < length:
        result.append((at, length))
    return result


class Tests(unittest.TestCase):
    def test_empty_and_allocated_zero_are_distinct(self):
        self.assertEqual(holes([], 10), [(0, 10)])
        self.assertEqual(holes([[0, 10]], 10), [])
        self.assertEqual(holes([], 0), [])

    def test_noncanonical_ranges_rejected(self):
        for r in ([[1,1]], [[0,4],[4,5]], [[0,5],[3,8]], [[5,4]], [[-1,3]], [[1,11]], [[True,3]], [[0,1]]*4097):
            with self.assertRaises(ValueError): validate(r,10)
        for n in (-1,2**63):
            with self.assertRaises(ValueError): validate([],n)

    def test_hole_crosses_chunks(self):
        r=[[2,5],[8,10]]
        verify_chunk(r,0,bytes([0,0,1,2]))
        verify_chunk(r,4,bytes([3,0,0,0,4,5,0]))
        with self.assertRaises(ValueError): verify_chunk(r,4,bytes([3,0,1,0,4]))

    def test_randomized_chunk_mask_equivalence(self):
        rng=random.Random(15)
        for _ in range(300):
            n=rng.randrange(1,128)
            mask=[rng.randrange(2) for _ in range(n)]
            ranges=[];begin=None
            for i,v in enumerate(mask+[0]):
                if v and begin is None: begin=i
                if not v and begin is not None: ranges.append([begin,i]);begin=None
            validate(ranges,n)
            a=rng.randrange(n);b=rng.randrange(a,n+1)
            data=bytes(rng.randrange(2) for _ in range(b-a))
            expected=all(v==0 or mask[a+i] for i,v in enumerate(data))
            try: verify_chunk(ranges,a,data);actual=True
            except ValueError: actual=False
            self.assertEqual(actual,expected)

    def test_all_holes_checked_before_any_change(self):
        source=bytes([4,0,0,0,5,0,7,0])
        ranges=[[0,1],[4,5]]
        with self.assertRaises(ValueError): verify_chunk(ranges,0,source)
        self.assertEqual(source[-2],7)

    def test_legacy_and_explicit_sparse_manifest(self):
        old={'created':1,'modified':2,'attributes':0,'ntfs_compressed':False}
        self.assertNotIn('sparse_ranges',json.loads(json.dumps(old)))
        new=dict(old,sparse_ranges=[])
        self.assertEqual(json.loads(json.dumps(new))['sparse_ranges'],[])

if __name__=='__main__': unittest.main(verbosity=2)
