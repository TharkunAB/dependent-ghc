-- | Record which definitions a stored proof used, and check them later.
-- See Note [Definition stamps].
module GHC.Iface.DefinitionStamp
  ( DefinitionUse(..)
  , DefinitionStamp, stampedName, StampedPart(..), stampDefinition
  , DefinitionChange(..), ChangeReason(..), changedDefinition
  ) where

import GHC.Prelude

import GHC.Driver.Env (HscEnv, lookupIfaceByModuleHsc)
import GHC.Iface.Load (findAndReadIfaceRaw)
import GHC.Types.Name (Name, isExternalName, isWiredInName, nameModule, nameOccName)
import GHC.Unit.Module (Module, getModuleInstantiation)
import GHC.Unit.Module.Env (ModuleEnv, emptyModuleEnv, extendModuleEnv, lookupModuleEnv)
import GHC.Unit.Module.ModIface (ModIface, mi_hash_fn, mi_iface_hash)
import GHC.Unit.Types (IsBootInterface(NotBoot))
import GHC.Data.Maybe (MaybeErr(..))
import GHC.Utils.Binary (Binary(..), getByte, putByte)
import GHC.Utils.Fingerprint (Fingerprint, fingerprint0)
import GHC.Utils.Outputable (Outputable(..), text, (<+>))
import GHC.Utils.Panic (panic)

import Control.DeepSeq (NFData(..))

{- Note [Definition stamps]
~~~~~~~~~~~~~~~~~~~~~~~~~~~
An interface can store a proof. A later compilation that uses the proof must
know if the definitions that the proof used are still the same. A stamp holds
the name of one definition and its fingerprint at the time of the use.

* 'GHC.Tc.Gen.SourceTable.recordDefinitionUses' makes the stamps. It also makes
  each definition a usage of the module, so that --make compiles the module
  again when a definition changes. 'changedDefinition' checks the stamps.
* A stamp reads only the interface of the module that defines the name. A
  fingerprint from another module on the path can be out of date. So a use of a
  body needs one stamp for each function that its equations reach.
* GHC can build the equations of a function from the simplified Core of a module
  of another unit. No fingerprint of a declaration covers that Core, but the
  hash of the whole interface does. See Note [Installed proof dependencies] in
  GHC.Iface.Make. The stamp of such a function holds that hash.
* The compiler defines a wired-in name, and no interface declares it. Its stamp
  always matches. The version of the interface file covers a change.
-}

-- | What a client took from a definition.
data DefinitionUse
  = DeclarationUse  -- ^ What its interface declares: its type, its certificates,
                    --   its constructors or the right-hand side of a synonym.
  | BodyUse         -- ^ Also its equations, and those of every function that
                    --   they reach.
  deriving Eq

-- | A definition and its fingerprint at the time of the use.
-- See Note [Definition stamps].
data DefinitionStamp = DefinitionStamp
  { ds_listed :: !Name         -- The first name in the list of uses that reaches it
  , ds_name   :: !Name
  , ds_part   :: !StampedPart
  , ds_hash   :: !Fingerprint }
  deriving Eq

-- | What the fingerprint of a stamp covers.
data StampedPart
  = StampedWiredIn      -- ^ Nothing. The compiler defines the name.
  | StampedDeclaration  -- ^ The declaration in the interface.
  | StampedBody         -- ^ The declaration and the body in the interface.
  | StampedInterface    -- ^ The whole interface of the module.
  deriving (Eq, Enum)

-- | The definition that a stamp describes.
stampedName :: DefinitionStamp -> Name
stampedName = ds_name

-- | A stamp that does not match.
data DefinitionChange = DefinitionChange
  { dc_listed  :: Name  -- ^ The name that the client gave to
                        --   'GHC.Tc.Gen.SourceTable.recordDefinitionUses'.
  , dc_changed :: Name  -- ^ The definition itself. For a 'BodyUse', it can be a
                        --   function that the listed one reaches.
  , dc_reason  :: ChangeReason }

-- | Why a stamp does not match.
data ChangeReason
  = DefinitionMissing  -- ^ No interface declares the name now.
  | DefinitionChanged  -- ^ The fingerprint is another one.
  deriving Eq

-- | Stamp a definition that a listed name reaches. Return 'Nothing' if no
-- interface declares it.
stampDefinition :: HscEnv -> Name -> StampedPart -> Name -> IO (Maybe DefinitionStamp)
stampDefinition hsc_env listed part0 name = do
    (_, hash) <- currentFingerprint hsc_env emptyModuleEnv part name
    pure (DefinitionStamp listed name part <$> hash)
  where
    part | isWiredInName name = StampedWiredIn
         | otherwise          = part0

-- | Find the first stamp that does not match.
--
-- This can run while GHC reads the interface that stores the stamps. It reads a
-- module that is not loaded from its file and adds nothing to the external
-- package table. It also works with an empty home package table (-c).
--
-- It records no usage. A module that uses a stored proof needs its own usages.
changedDefinition :: HscEnv -> [DefinitionStamp] -> IO (Maybe DefinitionChange)
changedDefinition hsc_env = go emptyModuleEnv
  where
    go _ [] = pure Nothing
    go read_ifaces (DefinitionStamp listed name part old : stamps) = do
      (read_ifaces', new) <- currentFingerprint hsc_env read_ifaces part name
      case new of
        Just hash | hash == old -> go read_ifaces' stamps
                  | otherwise   -> pure (Just (DefinitionChange listed name DefinitionChanged))
        Nothing                 -> pure (Just (DefinitionChange listed name DefinitionMissing))

-- | The fingerprint of a definition now. The environment holds the interfaces
-- that this check read from their files.
currentFingerprint :: HscEnv -> ModuleEnv (Maybe ModIface) -> StampedPart -> Name
                   -> IO (ModuleEnv (Maybe ModIface), Maybe Fingerprint)
currentFingerprint hsc_env read_ifaces part name
  | StampedWiredIn <- part    = pure (read_ifaces, Just fingerprint0)
  | not (isExternalName name) = pure (read_ifaces, Nothing)
  | otherwise = do
      let mod = nameModule name
      loaded <- lookupIfaceByModuleHsc hsc_env mod
      (read_ifaces', mb_iface) <- case (loaded, lookupModuleEnv read_ifaces mod) of
        (Just iface, _)        -> pure (read_ifaces, Just iface)
        (Nothing, Just known)  -> pure (read_ifaces, known)
        (Nothing, Nothing)     -> do
          found <- readStampedInterface hsc_env mod
          pure (extendModuleEnv read_ifaces mod found, found)
      pure (read_ifaces', mb_iface >>= fingerprint)
  where
    fingerprint iface
      | StampedInterface <- part = Just (mi_iface_hash iface)
      | otherwise                = snd <$> mi_hash_fn iface (nameOccName name)

readStampedInterface :: HscEnv -> Module -> IO (Maybe ModIface)
readStampedInterface hsc_env mod = do
    found <- findAndReadIfaceRaw hsc_env (text "stamped definition")
               (fst (getModuleInstantiation mod)) mod NotBoot
    pure $ case found of
      Succeeded (iface, _) -> Just iface
      Failed _             -> Nothing

instance Outputable DefinitionStamp where
  ppr (DefinitionStamp _ name part hash) = ppr name <+> ppr part <+> ppr hash

instance Outputable StampedPart where
  ppr part = text $ case part of
    StampedWiredIn     -> "wired in"
    StampedDeclaration -> "declaration"
    StampedBody        -> "body"
    StampedInterface   -> "interface"

instance Binary StampedPart where
  put_ bh = putByte bh . fromIntegral . fromEnum
  get bh = getByte bh >>= \case
    0 -> pure StampedWiredIn
    1 -> pure StampedDeclaration
    2 -> pure StampedBody
    3 -> pure StampedInterface
    _ -> panic "Binary.get(StampedPart): invalid tag"

instance Binary DefinitionStamp where
  put_ bh (DefinitionStamp listed name part hash) =
    put_ bh listed >> put_ bh name >> put_ bh part >> put_ bh hash
  get bh = DefinitionStamp <$> get bh <*> get bh <*> get bh <*> get bh

instance NFData DefinitionStamp where
  rnf (DefinitionStamp listed name part hash) = rnf listed `seq` rnf name `seq` part `seq` hash `seq` ()
