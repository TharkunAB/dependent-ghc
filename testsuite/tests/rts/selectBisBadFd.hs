{-# LANGUAGE ForeignFunctionInterface #-}

module Main (main) where

import Control.Concurrent
import Control.Exception
import Control.Monad (unless)
import Data.Word (Word8)
import Foreign.C.Types (CInt (..), CLong (..), CSize (..))
import Foreign.Marshal.Alloc (alloca)
import Foreign.Ptr (Ptr)
import Foreign.Storable (poke)
import GHC.Conc (BlockReason (BlockedOnOther), ThreadStatus (..), threadStatus)
import System.Posix.IO (createPipe)
import System.Posix.Types (Fd (..))

foreign import ccall unsafe "write" c_write :: CInt -> Ptr Word8 -> CSize -> IO CLong
foreign import ccall unsafe "close" c_close :: CInt -> IO CInt

waitBlocked :: ThreadId -> IO ()
waitBlocked tid = do
    state <- threadStatus tid
    case state of
        ThreadBlocked BlockedOnOther -> pure ()
        ThreadRunning -> yield >> waitBlocked tid
        _ -> fail ("Unexpected thread state " ++ show state)

startWait :: Fd -> IO (ThreadId, MVar (Either SomeException ()))
startWait fd = do
    result <- newEmptyMVar
    tid <- forkIO $ try (threadWaitRead fd) >>= putMVar result
    waitBlocked tid
    pure (tid, result)

main :: IO ()
main = do
    (goodRead, goodWrite) <- createPipe
    (badRead, badWrite) <- createPipe
    (_, goodResult) <- startWait goodRead
    (_, badResult) <- startWait badRead
    let Fd goodWriteRaw = goodWrite
        Fd badReadRaw = badRead
    alloca $ \byte -> do
        poke byte (42 :: Word8)
        wrote <- c_write goodWriteRaw byte 1
        unless (wrote == 1) (fail "Write failed")
    closed <- c_close badReadRaw
    unless (closed == 0) (fail "Close failed")
    good <- takeMVar goodResult
    bad <- takeMVar badResult
    putStrLn (either (const "good failed") (const "good ready") good)
    putStrLn (either (const "bad failed") (const "bad ready") bad)
