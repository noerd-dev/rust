<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'

interface TenantAccess {
    id: number
    name: string
    profile_name: string
}

const screen = useScreen()
const tenants = computed<TenantAccess[]>(() => screen.props.value.tenants ?? [])
</script>

<template>
    <section>
        <header>
            <div class="text-lg font-medium text-gray-900">
                {{ __('Tenant Access') }}
            </div>

            <p class="mt-1 text-sm text-gray-600">
                {{ __('Overview of your current access rights to tenants and assigned profiles.') }}
            </p>
        </header>

        <div class="mt-6 space-y-6">
            <div>
                <div class="pb-4 font-medium text-gray-700">
                    {{ __('Access to the following tenants:') }}
                </div>

                <div v-if="tenants.length > 0" class="pl-2 space-y-3">
                    <div v-for="tenant in tenants" :key="tenant.id" class="max-w-2xl">
                        <div class="relative flex items-center py-2 px-4 bg-gray-50 rounded-lg border">
                            <div class="flex items-center">
                                <!-- Read-only indicator instead of checkbox -->
                                <div class="flex h-6 items-center">
                                    <svg class="h-5 w-5 text-green-500" fill="currentColor" viewBox="0 0 20 20">
                                        <path
                                            fill-rule="evenodd"
                                            d="M10 18a8 8 0 100-16 8 8 0 000 16zm3.707-9.293a1 1 0 00-1.414-1.414L9 10.586 7.707 9.293a1 1 0 00-1.414 1.414l2 2a1 1 0 001.414 0l4-4z"
                                            clip-rule="evenodd"
                                        />
                                    </svg>
                                </div>
                                <span class="ml-3 text-sm font-medium text-gray-900">
                                    {{ tenant.name }}
                                </span>
                            </div>

                            <div class="ml-auto">
                                <!-- Read-only display instead of select -->
                                <span class="inline-flex items-center px-3 py-1 rounded-full text-sm font-medium bg-brand-primary/10 text-brand-primary">
                                    {{ tenant.profile_name }}
                                </span>
                            </div>
                        </div>
                    </div>
                </div>
                <div v-else class="pl-2">
                    <div class="text-sm text-gray-500 bg-gray-50 p-4 rounded-lg">
                        {{ __('You currently have no access to tenants.') }}
                    </div>
                </div>
            </div>
        </div>
    </section>
</template>
