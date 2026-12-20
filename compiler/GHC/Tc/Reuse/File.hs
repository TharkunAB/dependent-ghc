{-# OPTIONS_GHC -Wno-orphans #-}
-- | The file M.defs with the results of the checked definitions of a module.
module GHC.Tc.Reuse.File
  ( ModuleKey(..), compilerIdentity, interfaceIdentity
  , definitionsFile, writeDefinitions, readDefinitions, definitionHash
  ) where

import GHC.Prelude

import GHC.Hs.Expr (SourceFacts(..))
import GHC.Iface.Binary (CompressionIFace(NormalCompression), TraceBinIFace(QuietBinIFace), getWithUserData, putWithUserData)
import GHC.Iface.Recomp.Binary (computeFingerprint, putNameLiterally)
import GHC.Settings.Config (cProjectGitCommitId, cProjectVersion)
import GHC.Settings.Constants (hiVersion)
import GHC.Tc.Reuse.State (StoredDefinition(..), StoredUses(..))
import GHC.Types.Name.Cache (NameCache)
import GHC.Unit.Module (Module)
import GHC.Unit.Module.Location (ModLocation, ml_hi_file)
import GHC.Unit.Module.ModIface (IfaceSelfRecomp, ModIface_, mi_self_recomp_info)
import GHC.Utils.Binary
import GHC.Utils.Exception (IOException, evaluate)
import GHC.Utils.Fingerprint (Fingerprint, fingerprintByteString, fingerprintString)
import GHC.Utils.Misc (withAtomicRename)
import GHC.Utils.Panic (tryMost)

import Control.Exception (try)
import Control.Monad (void)
import qualified Data.ByteString as BS
import qualified Data.ByteString.Char8 as BC
import System.Directory (createDirectoryIfMissing, getFileSize, getModificationTime)
import System.Environment (getExecutablePath)
import System.FilePath ((-<.>), takeDirectory)

{- Note [The file of stored definitions]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
With -freuse-definitions, GHC writes M.defs next to M.hi. It holds a 'ModuleKey' and
the 'StoredDefinition's of the module.

* The first line has a checksum of the rest. GHC writes the file under another name
  and then renames it. A file that GHC cannot read counts as no file.
* 'mk_compiler' is the version of the interface format, the commit, and the path, size
  and time of the running program. Two builds of one commit have the same version, but
  they can be different compilers.
* 'mk_interface' ties the file to its interface. It covers the hash of the source and
  all usages. GHC trusts the stored results only if the usages of M.hi still hold, so
  these must be the usages of the same compilation. If another compilation writes M.hi
  later, without this flag or with an error after the type checker, they differ.
* No hash of the interface covers the file. GHC writes it only with the flag, and
  without the flag it neither reads nor deletes it.
-}

-- | What must be the same for all definitions of the module.
-- See Note [The file of stored definitions].
data ModuleKey = ModuleKey
  { mk_compiler  :: !Fingerprint
  , mk_module    :: !Module
  , mk_interface :: !Fingerprint
  , mk_flags     :: !Fingerprint
  , mk_rest      :: !Fingerprint   -- ^ 'GHC.Tc.Reuse.State.sh_rest'
  } deriving Eq

-- | Identify the running compiler. See Note [The file of stored definitions].
compilerIdentity :: IO Fingerprint
compilerIdentity = do
    program <- getExecutablePath
    size    <- getFileSize program
    time    <- getModificationTime program
    pure (fingerprintString (show (hiVersion, cProjectVersion, cProjectGitCommitId, program, size, time)))

-- | Identify the compilation that made an interface. 'Nothing' if the interface has no
-- information for the recompilation check.
interfaceIdentity :: ModIface_ phase -> Maybe Fingerprint
interfaceIdentity iface = hash <$> mi_self_recomp_info iface
  where
    hash :: IfaceSelfRecomp -> Fingerprint
    hash = computeFingerprint putNameLiterally

definitionsFile :: ModLocation -> FilePath
definitionsFile location = ml_hi_file location -<.> "defs"

-- | Write the key, the interfaces to load before a reuse, and the definitions.
writeDefinitions :: FilePath -> ModuleKey -> [Module] -> [StoredDefinition] -> IO ()
writeDefinitions file key loaded defs = do
    createDirectoryIfMissing True (takeDirectory file)   -- GHC writes the interface later
    bh <- openBinMem (1024 * 1024)
    putWithUserData QuietBinIFace NormalCompression bh (key, loaded, defs)
    withBinBuffer bh $ \contents ->
      withAtomicRename file $ \temp ->
        BS.writeFile temp (BS.concat [checksum contents, contents])

-- | The interfaces and the definitions, if the file exists, is complete and has an
-- equal key.
readDefinitions :: NameCache -> FilePath -> ModuleKey -> IO ([Module], [StoredDefinition])
readDefinitions name_cache file key = do
    found <- try (BS.readFile file) :: IO (Either IOException BS.ByteString)
    case BS.splitAt checksum_size <$> found of
      Right (expected, contents) | expected == checksum contents -> do
        decoded <- tryMost $ do
          bh <- unsafeUnpackBinBuffer contents
          (key', loaded, defs) <- getWithUserData name_cache bh
          if key' == key then (loaded, defs) <$ void (evaluate (length defs)) else pure ([], [])
        pure (either (const ([], [])) id decoded)
      _ -> pure ([], [])

-- | Hash a stored definition, for -dcheck-reused-definitions.
definitionHash :: StoredDefinition -> Fingerprint
definitionHash = computeFingerprint putNameLiterally

checksum :: BS.ByteString -> BS.ByteString
checksum contents = BC.pack ("GHC definitions " ++ show (fingerprintByteString contents) ++ "\n")

checksum_size :: Int
checksum_size = BS.length (checksum BS.empty)   -- a fingerprint always has 32 digits

instance Binary ModuleKey where
  put_ bh (ModuleKey a b c d e) = put_ bh a >> put_ bh b >> put_ bh c >> put_ bh d >> put_ bh e
  get bh = ModuleKey <$> get bh <*> get bh <*> get bh <*> get bh <*> get bh

instance Binary StoredDefinition where
  put_ bh (StoredDefinition a b c d e f g) =
    put_ bh a >> put_ bh b >> put_ bh c >> put_ bh d >> put_ bh e >> put_ bh f >> put_ bh g
  get bh = StoredDefinition <$> get bh <*> get bh <*> get bh <*> get bh <*> get bh <*> get bh <*> get bh

instance Binary StoredUses where
  put_ bh (StoredUses a b c d e f g h i j k) =
    put_ bh a >> put_ bh b >> put_ bh c >> put_ bh d >> put_ bh e >> put_ bh f >> put_ bh g >> put_ bh h
      >> put_ bh i >> put_ bh j >> put_ bh k
  get bh = StoredUses <$> get bh <*> get bh <*> get bh <*> get bh <*> get bh <*> get bh <*> get bh <*> get bh
                      <*> get bh <*> get bh <*> get bh

instance Binary SourceFacts where
  put_ bh (SourceFacts a b c d e f) = put_ bh a >> put_ bh b >> put_ bh c >> put_ bh d >> put_ bh e >> put_ bh f
  get bh = SourceFacts <$> get bh <*> get bh <*> get bh <*> get bh <*> get bh <*> get bh
