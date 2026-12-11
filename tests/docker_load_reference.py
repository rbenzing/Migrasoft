"""Independent archive policy and hash fixtures. Not Docker or Rust execution."""
import hashlib, io, json, tarfile, unittest

def digest(b): return hashlib.sha256(b).hexdigest()
def tar(entries):
    out=io.BytesIO()
    with tarfile.open(fileobj=out,mode='w',format=tarfile.USTAR_FORMAT) as t:
        for name,b in entries:
            h=tarfile.TarInfo(name);h.size=len(b);t.addfile(h,io.BytesIO(b))
    return out.getvalue()
def members(b):
    with tarfile.open(fileobj=io.BytesIO(b),mode='r:') as t:
        out={}
        for item in t:
            if not item.isfile() or item.name in out or any(x in ('','.','..') for x in item.name.split('/')):raise ValueError('member')
            out[item.name]=t.extractfile(item).read()
        return out

def normalize(src,sha,image):
    if digest(src)!=sha:raise ValueError('archive hash')
    m=members(src);man=json.loads(m['manifest.json'])
    if len(man)!=1:raise ValueError('one image')
    man=man[0];config=m[man['Config']]
    if 'sha256:'+digest(config)!=image:raise ValueError('config')
    root=json.loads(config)['rootfs'];paths=man['Layers']
    if root['type']!='layers' or len(paths)!=len(root['diff_ids']):raise ValueError('rootfs')
    layers=[]
    for p,d in zip(paths,root['diff_ids']):
        b=m[p]
        if len(b)<1024 or len(b)%512 or 'sha256:'+digest(b)!=d:raise ValueError('layer')
        layers.append(b)
    name=image[7:]+'.json';names=[f'layer-{i:04}.tar' for i in range(len(layers))]
    return tar([(name,config),*zip(names,layers),('manifest.json',json.dumps([{'Config':name,'RepoTags':[],'Layers':names}]).encode())])

def fixture(tags=None,mutate=False,multi=False):
    layer=tar([('file.txt',b'fixture')]);config=json.dumps({'rootfs':{'type':'layers','diff_ids':['sha256:'+digest(layer)]},'os':'linux','architecture':'amd64'}).encode()
    man={'Config':'config.json','RepoTags':tags,'Layers':['blob/layer.tar']}
    entries=[('config.json',config),('blob/layer.tar',(b'x'+layer[1:]) if mutate else layer),('manifest.json',json.dumps([man,man] if multi else [man]).encode()),('index.json',b'{"annotations":{"org.opencontainers.image.ref.name":"existing:latest"}}'),('repositories',b'{"existing":{"latest":"id"}}')]
    b=tar(entries);return b,digest(b),'sha256:'+digest(config),layer

class DockerLoadReference(unittest.TestCase):
    def test_preserve_config_and_layer_remove_all_outer_tag_metadata(self):
        b,sha,id,layer=fixture(['existing:latest']);out=members(normalize(b,sha,id));self.assertEqual(set(out),{id[7:]+'.json','layer-0000.tar','manifest.json'});self.assertEqual(out['layer-0000.tar'],layer);self.assertEqual('sha256:'+digest(out[id[7:]+'.json']),id);self.assertEqual(json.loads(out['manifest.json'])[0]['RepoTags'],[])
    def test_wrong_archive_and_image_digests(self):
        b,sha,id,_=fixture()
        for a,i in [('0'*64,id),(sha,'sha256:'+'0'*64)]:
            with self.assertRaises(ValueError):normalize(b,a,i)
    def test_wrong_layer_digest(self):
        b,sha,id,_=fixture(mutate=True)
        with self.assertRaises(ValueError):normalize(b,sha,id)
    def test_multiple_images_rejected(self):
        b,sha,id,_=fixture(multi=True)
        with self.assertRaises(ValueError):normalize(b,sha,id)
    def test_unsafe_and_duplicate_outer_paths_rejected(self):
        for entries in [[('../outside',b'x')],[('same',b'x'),('same',b'y')]]:
            with self.assertRaises(ValueError):members(tar(entries))
if __name__=='__main__':unittest.main(verbosity=2)
