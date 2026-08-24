import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { client } from '../lib/client'

export default function Login() {
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const navigate = useNavigate()
  const qc = useQueryClient()

  const { data: status, isLoading } = useQuery({
    queryKey: ['auth-status'],
    queryFn: () => client.authStatus(),
  })

  async function handleSubmit(e) {
    e.preventDefault()
    setError('')

    try {
      if (status?.initialized) {
        await client.login(password)
      } else {
        await client.setupOwnerPassword(password)
      }

      await qc.invalidateQueries({ queryKey: ['auth-status'] })
      navigate('/timer')
    } catch (err) {
      setError(err?.message || 'Unable to continue')
    }
  }

  if (isLoading) {
    return <div className="min-h-screen bg-gray-50 flex items-center justify-center text-sm text-gray-400">Loading...</div>
  }

  const isSetup = !status?.initialized

  return (
    <div className="min-h-screen bg-gray-50 flex items-center justify-center">
      <div className="bg-white rounded-2xl shadow-sm border border-gray-200 p-8 w-full max-w-sm">
        <h1 className="text-2xl font-bold text-gray-900 mb-1">Timekeeper</h1>
        <p className="text-gray-500 text-sm mb-6">
          {isSetup ? 'Create a local password for this Mac' : 'Enter your password to continue'}
        </p>
        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label className="block text-sm font-medium text-gray-700 mb-1">Password</label>
            <input
              type="password"
              value={password}
              onChange={e => setPassword(e.target.value)}
              className="w-full border border-gray-300 rounded-lg px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
              minLength={4}
              required
            />
          </div>
          {error && <p className="text-red-500 text-sm">{error}</p>}
          <button
            type="submit"
            className="w-full bg-blue-600 text-white rounded-lg px-4 py-2 text-sm font-medium hover:bg-blue-700 transition"
          >
            {isSetup ? 'Create password' : 'Sign in'}
          </button>
        </form>
      </div>
    </div>
  )
}
