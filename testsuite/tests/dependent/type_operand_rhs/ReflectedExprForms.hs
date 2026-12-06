{-# LANGUAGE DependentTypes, GADTs, LambdaCase, MultiWayIf,
             PartialTypeSignatures, TupleSections, TypeApplications #-}
{-# OPTIONS_GHC -Wno-partial-type-signatures #-}
module Main (main) where

import Data.Kind (Type)
import Type.Reflection (TypeRep, eqTypeRep, typeRep)

type MyRep a = TypeRep a
type MyRep0 = TypeRep

withOuterSig :: TypeRep (Int -> Bool)
withOuterSig = (Int -> Bool) :: TypeRep (Int -> Bool)

withOuterSigPar :: TypeRep (Int -> Bool)
withOuterSigPar = ((Int -> Bool) :: TypeRep (Int -> Bool))

noOuterSig = (Int -> Bool) :: TypeRep (Int -> Bool)

withKindSig :: TypeRep (Int -> Bool)
withKindSig = (Int -> Bool) :: Type

withBothSigs :: TypeRep (Int -> Bool)
withBothSigs = ((Int -> Bool) :: Type) :: TypeRep (Int -> Bool)

withSynonym :: TypeRep (Int -> Bool)
withSynonym = (Int -> Bool) :: MyRep (Int -> Bool)

withUnsatSynonym :: TypeRep (Int -> Bool)
withUnsatSynonym = (Int -> Bool) :: MyRep0 (Int -> Bool)

withPartialSig :: TypeRep (Int -> Bool)
withPartialSig = (Int -> Bool) :: TypeRep _

inId :: TypeRep (Int -> Bool)
inId = id ((Int -> Bool) :: TypeRep (Int -> Bool))

inIf :: Bool -> TypeRep (Int -> Bool) -> TypeRep (Int -> Bool)
inIf b rep = if b then ((Int -> Bool) :: TypeRep (Int -> Bool)) else rep

inShow :: String
inShow = show ((Int -> Bool) :: TypeRep (Int -> Bool))

inEqTypeRep :: Bool
inEqTypeRep =
  case eqTypeRep ((Int -> Bool) :: TypeRep (Int -> Bool)) (typeRep @(Int -> Bool)) of
    Just _  -> True
    Nothing -> False

ex5 :: foreach (a :: Type) -> a -> a
ex5 _ x = x

inRetained :: Int -> Bool
inRetained = ex5 ((Int -> Bool) :: TypeRep (Int -> Bool)) (> 0)

inRetainedKind :: Int
inRetainedKind = ex5 (Int :: Type) 42

secRight :: TypeRep (Int -> Bool) -> (TypeRep (Int -> Bool), TypeRep (Bool -> Int))
secRight = (, Bool -> Int)

secLeft :: TypeRep (Bool -> Int) -> (TypeRep (Int -> Bool), TypeRep (Bool -> Int))
secLeft = (Int -> Bool, )

secTriple :: Int -> Bool -> (Int, TypeRep (Int -> Bool), Bool)
secTriple = (, Int -> Bool, )

secNested :: Int -> (Int, [TypeRep (Bool -> Int)])
secNested = (, [Bool -> Int])

secNoOuter = (, (Bool -> Int) :: TypeRep (Bool -> Int))

inCase :: Bool -> TypeRep (Int -> Bool)
inCase b = case b of
  True  -> (Int -> Bool)
  False -> typeRep

inLamCase :: Bool -> TypeRep (Int -> Bool)
inLamCase = \case
  True  -> (Int -> Bool)
  False -> typeRep

inMultiIf :: Bool -> TypeRep (Int -> Bool)
inMultiIf b = if | b         -> (Int -> Bool)
                 | otherwise -> typeRep

inLet :: TypeRep (Int -> Bool)
inLet = let _unused = () in (Int -> Bool)

data Box = Box { boxRep :: TypeRep (Int -> Bool) }

inRecord :: Box
inRecord = Box { boxRep = Int -> Bool }

inRecordUpd :: Box -> Box
inRecordUpd b = b { boxRep = Int -> Bool }

inList :: [TypeRep (Int -> Bool)]
inList = [Int -> Bool, typeRep]

inCompleteTuple :: (TypeRep (Int -> Bool), TypeRep (Bool -> Int))
inCompleteTuple = (Int -> Bool, Bool -> Int)

main :: IO ()
main = do
  let expected  = typeRep @(Int -> Bool)
      expected2 = typeRep @(Bool -> Int)
      okSigs = all (== expected)
        [ withOuterSig, withOuterSigPar, noOuterSig, withKindSig
        , withBothSigs, withSynonym, withUnsatSynonym, withPartialSig
        , inId, inIf True (error "unused else branch")
        ]
        && inShow == show expected
        && inEqTypeRep
        && inRetained 3 && not (inRetained 0)
        && inRetainedKind == 42
      okSections =
        secRight expected == (expected, expected2)
        && secLeft expected2 == (expected, expected2)
        && secTriple 7 True == (7, expected, True)
        && secNested 9 == (9, [expected2])
        && secNoOuter (1 :: Int) == (1, expected2)
      okForms =
        inCase True == expected && inCase False == expected
        && inLamCase True == expected && inLamCase False == expected
        && inMultiIf True == expected && inMultiIf False == expected
        && inLet == expected
        && boxRep inRecord == expected
        && boxRep (inRecordUpd (Box expected)) == expected
        && inList == [expected, expected]
        && inCompleteTuple == (expected, expected2)
  print (okSigs && okSections && okForms)
