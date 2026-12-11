"""Independent policy/SQLite reference tests; never claim Rust or Windows execution."""
import hashlib, pathlib, sqlite3, struct, tempfile, unittest, ipaddress

def msi_report(exit_code, installed, expected):
    return exit_code in (0,3010,1641) and installed==expected, exit_code in (3010,1641)

def parse_ipv4_table(data):
    if len(data)<4: raise ValueError('header')
    count=struct.unpack_from('<I',data)[0]
    if count>16384 or 4+24*count>len(data): raise ValueError('bounds')
    rows=[]
    for i in range(count):
        off=4+i*24; ip=str(ipaddress.IPv4Address(data[off:off+4])); idx=struct.unpack_from('<I',data,off+4)[0]
        if idx and ip!='0.0.0.0': rows.append((ip,idx))
    return sorted(set(rows))

def choose_route(rows, source, best):
    candidates=[idx for ip,idx in rows if ip==source]
    if candidates!=[best]: raise ValueError('ambiguous or mismatch')
    return best

class CompletionReference(unittest.TestCase):
    def test_installer_success_requires_registration(self):
        self.assertEqual(msi_report(0,'1.2','1.2'),(True,False))
        for observed in ('2.0',None): self.assertEqual(msi_report(0,observed,'1.2'),(False,False))
        for code in (1602,1603,1618): self.assertEqual(msi_report(code,'1.2','1.2'),(False,False))
    def test_reboot_separate_from_success(self):
        for code in (3010,1641):
            self.assertEqual(msi_report(code,None,'1.2'),(False,True))
            self.assertEqual(msi_report(code,'1.2','1.2'),(True,True))
    def test_ipv4_table_truncation(self):
        row=struct.pack('<I',1)+bytes((169,254,1,2))+struct.pack('<I',7)+bytes((255,255,0,0))+bytes(12)
        self.assertEqual(parse_ipv4_table(row),[('169.254.1.2',7)])
        for i in range(len(row)):
            with self.assertRaises(ValueError): parse_ipv4_table(row[:i])
    def test_route_mismatch_and_duplicate(self):
        self.assertEqual(choose_route([('169.254.1.2',7)],'169.254.1.2',7),7)
        for rows,best in [([],7),([('169.254.1.2',7)],8),([('169.254.1.2',7),('169.254.1.2',8)],7)]:
            with self.assertRaises(ValueError): choose_route(rows,'169.254.1.2',best)
    def test_sqlite_online_backup_includes_committed_wal(self):
        with tempfile.TemporaryDirectory() as td:
            base=pathlib.Path(td); source=base/'source.db'; target=base/'snapshot.sqlite3'; live=sqlite3.connect(source)
            try:
                live.execute('PRAGMA journal_mode=WAL');live.execute('PRAGMA wal_autocheckpoint=0');live.execute('CREATE TABLE fixture (v TEXT)');live.execute("INSERT INTO fixture VALUES ('committed')");live.commit()
                self.assertTrue(pathlib.Path(str(source)+'-wal').exists())
                readonly=sqlite3.connect(source.as_uri()+'?mode=ro',uri=True);out=sqlite3.connect(target)
                try:
                    readonly.backup(out,pages=128); self.assertEqual(out.execute('PRAGMA journal_mode=DELETE').fetchone()[0],'delete');self.assertEqual(out.execute('PRAGMA quick_check(1)').fetchone()[0],'ok')
                finally: out.close();readonly.close()
                live.execute("INSERT INTO fixture VALUES ('later')");live.commit()
                recovered=sqlite3.connect(target.as_uri()+'?mode=ro',uri=True)
                try: self.assertEqual(recovered.execute('SELECT v FROM fixture').fetchall(),[('committed',)])
                finally: recovered.close()
                for suffix in ('-wal','-shm','-journal'): self.assertFalse(pathlib.Path(str(target)+suffix).exists())
                self.assertEqual(len(hashlib.sha256(target.read_bytes()).hexdigest()),64)
            finally: live.close()

if __name__=='__main__': unittest.main(verbosity=2)
