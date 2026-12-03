{-# LANGUAGE DependentTypes, KindSignatures, TemplateHaskell, UnicodeSyntax #-}
module ExprSigTokenInput where

import qualified Data.Kind as K
import Language.Haskell.TH (Exp(ConE, SigE), Type(ConT, SigT))

ascii = (True {- decoy ∷ :: -} :: (Bool ∷ K.Type))
unicode = (False {- decoy :: ∷ -} ∷ (Bool :: K.Type))
generated = $(pure (SigE (ConE 'True) (SigT (ConT ''Bool) (ConT ''K.Type))))

patterns :: foreach (t :: K.Type) -> Bool
patterns t = case t of
  (Int {- ∷ -} :: K.Type) -> True
  (Bool {- :: -} ∷ K.Type) -> True
  type (Char {- ∷ -} :: K.Type) -> True
  type (Ordering {- :: -} ∷ K.Type) -> True
  _ -> False
